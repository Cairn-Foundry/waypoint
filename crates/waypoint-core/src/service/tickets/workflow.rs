// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Moving a ticket through its statuses and its column, and the atomic claim of the work.

use serde_json::json;
use waypoint_api::{Category, MoveTicket, Ticket};

use super::{key_of, open_dependencies};
use crate::rules::position;
use crate::service::{Entity, find_ticket};
use crate::{ActorCtx, Error, Loaded, Result, Workspace};

impl Workspace {
    /// Changes the status of a ticket. The DoR guards ready; only a human may force it, and it is traced.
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
                    None,
                )?;
            }
            let neighbour = |key: &Option<Option<String>>| -> Result<Option<String>> {
                match key {
                    Some(Some(key)) => Ok(Some(find_ticket(tx, key)?.position)),
                    _ => Ok(None),
                }
            };
            let lower = neighbour(&input.after)?;
            let upper = neighbour(&input.before)?;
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
            let open = open_dependencies(tx, &loaded, &ticket.id)?;
            if ticket.blocked_manual || !open.is_empty() {
                let why = if open.is_empty() {
                    ticket
                        .blocked_reason
                        .clone()
                        .unwrap_or_else(|| "blocked by hand".into())
                } else {
                    format!("waits for {}", open.join(", "))
                };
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

    /// Hands a ticket back: the default ready status, and the caller leaves its assignees.
    pub fn release_ticket(&self, ctx: &ActorCtx, key: &str, reason: Option<&str>) -> Result<Ticket> {
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let mut ticket = find_ticket(tx, key)?;
            if loaded.category_of(&ticket.status_id) != Category::InProgress {
                return Err(Error::Conflict(format!("{} is not in progress", key_of(tx, &ticket)?)));
            }
            let target = loaded.default_status(Category::Ready)?.clone();
            if let Some(reason) = reason.map(str::trim).filter(|r| !r.is_empty()) {
                self.insert_comment(tx, ctx, &ticket, reason)?;
            }
            tx.delete_assignee(&ticket.id, &ctx.actor_id)?;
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
