// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Moving a ticket through its statuses and its column, and the atomic claim of the work.

use serde_json::json;
use waypoint_api::{Category, MoveTicket, Ticket};

use super::{key_of, why_blocked};
use crate::rules::position;
use crate::service::{Entity, find_ticket, require_open};
use crate::store::TicketQuery;
use crate::{ActorCtx, Error, Loaded, Result, Workspace};

impl Workspace {
    /// Changes the status of a ticket. The DoR guards ready, the start of the work from before ready, and
    /// done from anything but ready or in progress; only a human may force it, and it is traced. A blocked ticket never starts.
    pub fn set_status(
        &self,
        ctx: &ActorCtx,
        key: &str,
        status: &str,
        force: bool,
        reason: Option<&str>,
    ) -> Result<Ticket> {
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let mut ticket = find_ticket(tx, key)?;
            let target = loaded.resolve_status(status)?.clone();
            self.change_status(tx, ctx, &loaded, &mut ticket, &target, force, reason)?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    /// Drag and drop: a new place in a column, maybe in another status.
    pub fn move_ticket(&self, ctx: &ActorCtx, input: MoveTicket) -> Result<Ticket> {
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let mut ticket = find_ticket(tx, &input.key)?;
            let previous_status = ticket.status_id.clone();
            if let Some(status) = input.status.as_deref() {
                let target = loaded.resolve_status(status)?.clone();
                self.change_status(
                    tx,
                    ctx,
                    &loaded,
                    &mut ticket,
                    &target,
                    input.force.unwrap_or(false),
                    input.reason.as_deref(),
                )?;
            }
            // A neighbour of another column orders nothing here: its key would tie with a ticket of this one.
            let neighbour = |field: &str, key: &Option<Option<String>>| -> Result<Option<String>> {
                match key {
                    Some(Some(key)) => {
                        let other = find_ticket(tx, key)?;
                        if other.id == ticket.id
                            || other.project_id != ticket.project_id
                            || other.status_id != ticket.status_id
                        {
                            return Err(Error::invalid(
                                field,
                                format!("`{key}` is not another ticket of this column"),
                            ));
                        }
                        Ok(Some(other.position))
                    }
                    _ => Ok(None),
                }
            };
            let mut lower = neighbour("after", &input.after)?;
            let mut upper = neighbour("before", &input.before)?;
            // `after: null` means the top and `before: null` the bottom: with no key on either side they name an
            // end of the column, never the empty range, whose midpoint would tie with another ticket.
            if lower.is_none() && upper.is_none() && (input.after.is_some() || input.before.is_some()) {
                let column: Vec<String> = tx
                    .list_tickets(&TicketQuery {
                        project_id: ticket.project_id.clone(),
                        without_project: ticket.project_id.is_none(),
                        status_id: Some(ticket.status_id.clone()),
                        // A trashed ticket keeps its place to come back to, as `last_position` counts it.
                        include_deleted: true,
                        ..Default::default()
                    })?
                    .into_iter()
                    .filter(|row| row.ticket.id != ticket.id)
                    .map(|row| row.ticket.position)
                    .collect();
                if input.after.is_some() && input.before.is_none() {
                    upper = column.iter().min().cloned();
                } else {
                    lower = column.iter().max().cloned();
                }
            }
            if input.after.is_some() || input.before.is_some() {
                ticket.position = position::between(lower.as_deref(), upper.as_deref());
                ticket.updated_at = self.now();
                tx.update_ticket(&ticket)?;
                // A move across columns is already told by its status change: one gesture, one entry.
                if ticket.status_id == previous_status {
                    self.log(tx, ctx, Entity::ticket(&ticket), "ticket.moved", json!({}))?;
                }
            }
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    /// Takes a ready, unblocked ticket for the caller, atomically: two callers never both win.
    pub fn claim_ticket(&self, ctx: &ActorCtx, key: &str) -> Result<Ticket> {
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let ticket = find_ticket(tx, key)?;
            let ticket_key = key_of(tx, &ticket)?;
            // An archived project takes no new work, as it takes no new ticket.
            if let Some(project) = tx
                .projects()?
                .iter()
                .find(|p| Some(&p.id) == ticket.project_id.as_ref())
            {
                require_open(project)?;
            }
            match loaded.category_of(&ticket.status_id) {
                Category::Ready => {}
                Category::InProgress => {
                    return Err(Error::AlreadyClaimed(format!("{ticket_key} is already in progress")));
                }
                other => {
                    return Err(Error::NotReady(format!(
                        "{ticket_key} is in the category {}, not ready",
                        other.as_str()
                    )));
                }
            }
            if let Some(why) = why_blocked(tx, &loaded, &ticket)? {
                return Err(Error::Blocked(format!("{ticket_key} is blocked: {why}")));
            }
            let target = loaded.default_status(Category::InProgress)?.clone();
            let now = self.now();
            // The ticket joins the end of its new column, like any status change, never on a sibling's key.
            let place = position::after(tx.last_position(ticket.project_id.as_deref(), &target.id)?.as_deref());
            if !tx.claim(&ticket.id, &target.id, &place, &now)? {
                return Err(Error::AlreadyClaimed(format!(
                    "{ticket_key} was just claimed by someone else"
                )));
            }
            if !tx.assignees(&ticket.id)?.contains(&ctx.actor_id) {
                tx.insert_assignee(&ticket.id, &ctx.actor_id, &ctx.actor_id, &now)?;
            }
            self.log(
                tx,
                ctx,
                Entity::ticket(&ticket),
                "ticket.claimed",
                json!({ "to": target.name }),
            )?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    /// Hands a ticket back: the default ready status, and the caller leaves its assignees. Only an assignee
    /// or an administrator releases; an administrator who is not on the ticket takes every assignee off it,
    /// so no claimer stays on work handed back.
    pub fn release_ticket(&self, ctx: &ActorCtx, key: &str, reason: Option<&str>) -> Result<Ticket> {
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let mut ticket = find_ticket(tx, key)?;
            if loaded.category_of(&ticket.status_id) != Category::InProgress {
                return Err(Error::Conflict(format!("{} is not in progress", key_of(tx, &ticket)?)));
            }
            let assignees = tx.assignees(&ticket.id)?;
            let leaving = if assignees.contains(&ctx.actor_id) {
                vec![ctx.actor_id.clone()]
            } else if ctx.is_admin {
                assignees
            } else {
                return Err(Error::Forbidden(format!(
                    "only an assignee or an administrator releases {}",
                    key_of(tx, &ticket)?
                )));
            };
            let target = loaded.default_status(Category::Ready)?.clone();
            if let Some(reason) = reason.map(str::trim).filter(|r| !r.is_empty()) {
                self.insert_comment(tx, ctx, &ticket, reason)?;
            }
            for actor_id in &leaving {
                tx.delete_assignee(&ticket.id, actor_id)?;
                if *actor_id != ctx.actor_id {
                    let handle = loaded
                        .actors
                        .iter()
                        .find(|a| a.id == *actor_id)
                        .map(|a| a.handle.clone());
                    self.log(
                        tx,
                        ctx,
                        Entity::ticket(&ticket),
                        "assignee.removed",
                        json!({ "actor": handle }),
                    )?;
                }
            }
            self.enter_status(tx, ctx, &loaded, &mut ticket, &target, false)?;
            self.log(
                tx,
                ctx,
                Entity::ticket(&ticket),
                "ticket.released",
                json!({ "reason": reason }),
            )?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }
}
