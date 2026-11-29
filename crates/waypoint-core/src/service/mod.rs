// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The services of the workspace, one module per aggregate, and the helpers they share.

use serde_json::Value;

use crate::rules::{INBOX_KEY, parse_ticket_key};
use crate::store::{ActivityRow, ProjectRow, TicketRow, Tx};
use crate::{ActorCtx, Error, Result, Workspace};

pub mod actors;
pub mod config;
pub mod milestones;
pub mod projects;
pub mod tickets;
pub mod views;

/// Where an activity entry points.
pub(crate) struct Entity<'a> {
    pub kind: &'a str,
    pub id: &'a str,
    pub ticket_id: Option<&'a str>,
    pub project_id: Option<&'a str>,
}

impl<'a> Entity<'a> {
    pub fn ticket(ticket: &'a TicketRow) -> Self {
        Entity {
            kind: "ticket",
            id: &ticket.id,
            ticket_id: Some(&ticket.id),
            project_id: ticket.project_id.as_deref(),
        }
    }

    pub fn project(project: &'a ProjectRow) -> Self {
        Entity {
            kind: "project",
            id: &project.id,
            ticket_id: None,
            project_id: Some(&project.id),
        }
    }

    pub fn config(kind: &'a str, id: &'a str) -> Self {
        Entity {
            kind,
            id,
            ticket_id: None,
            project_id: None,
        }
    }
}

impl Workspace {
    /// Writes the activity entry of a mutation, in the transaction of that mutation.
    pub(crate) fn log(
        &self,
        tx: &mut dyn Tx,
        ctx: &ActorCtx,
        entity: Entity<'_>,
        kind: &str,
        payload: Value,
    ) -> Result<()> {
        tx.insert_activity(&ActivityRow {
            id: 0,
            actor_id: ctx.actor_id.clone(),
            entity_type: entity.kind.to_owned(),
            entity_id: entity.id.to_owned(),
            ticket_id: entity.ticket_id.map(str::to_owned),
            project_id: entity.project_id.map(str::to_owned),
            kind: kind.to_owned(),
            payload,
            created_at: self.now(),
        })?;
        Ok(())
    }
}

/// Finds a project by key (any case) or id.
pub(crate) fn find_project(tx: &dyn Tx, key_or_id: &str) -> Result<ProjectRow> {
    let wanted = key_or_id.trim();
    tx.projects()?
        .into_iter()
        .find(|project| project.key.eq_ignore_ascii_case(wanted) || project.id == wanted)
        .ok_or_else(|| Error::not_found(format!("project `{wanted}`")))
}

/// An archived project takes no new ticket: not created, captured nor moved into it.
pub(crate) fn require_open(project: &ProjectRow) -> Result<()> {
    if project.archived_at.is_some() {
        return Err(Error::Conflict(format!("the project {} is archived", project.key)));
    }
    Ok(())
}

/// Finds a ticket by key (`SNOW-12`, an old alias, `INBOX-4`) or by id.
pub(crate) fn find_ticket_any(tx: &dyn Tx, key: &str) -> Result<TicketRow> {
    let wanted = key.trim();
    let found = if let Some((project_key, number)) = parse_ticket_key(wanted) {
        let by_number = if project_key == INBOX_KEY {
            tx.ticket_by_number(None, number)?
        } else {
            match tx.projects()?.into_iter().find(|project| project.key == project_key) {
                Some(project) => tx.ticket_by_number(Some(&project.id), number)?,
                None => None,
            }
        };
        match by_number {
            Some(ticket) => Some(ticket),
            None => tx.ticket_by_alias(&wanted.to_ascii_uppercase())?,
        }
    } else {
        tx.ticket(wanted)?
    };
    found.ok_or_else(|| Error::not_found(format!("ticket `{wanted}`")))
}

/// Same as [`find_ticket_any`], a ticket in the trash excepted.
pub(crate) fn find_ticket(tx: &dyn Tx, key: &str) -> Result<TicketRow> {
    let ticket = find_ticket_any(tx, key)?;
    if ticket.deleted_at.is_some() {
        return Err(Error::not_found(format!(
            "ticket `{}` (it is in the trash)",
            key.trim()
        )));
    }
    Ok(ticket)
}

pub(crate) fn require_human(ctx: &ActorCtx, what: &str) -> Result<()> {
    if ctx.is_human() {
        Ok(())
    } else {
        Err(Error::Forbidden(format!("only a human can {what}")))
    }
}

/// Anyone may join a ticket or add someone to it, but only an administrator or the actor themself takes an
/// actor off it: nobody drops another from the work behind their back.
pub(crate) fn require_may_unassign(ctx: &ActorCtx, actor_id: &str) -> Result<()> {
    if ctx.is_admin || ctx.actor_id == actor_id {
        Ok(())
    } else {
        Err(Error::Forbidden(
            "only an administrator or the assignee themself removes an assignee".into(),
        ))
    }
}

pub(crate) fn clean_text(field: &str, value: &str, max: usize, is_required: bool) -> Result<String> {
    let value = value.trim();
    if is_required && value.is_empty() {
        return Err(Error::invalid(field, "required"));
    }
    if value.chars().count() > max {
        return Err(Error::invalid(field, format!("{max} characters at most")));
    }
    Ok(value.to_owned())
}
