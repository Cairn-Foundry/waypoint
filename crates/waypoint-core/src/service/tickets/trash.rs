// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The trash: a deleted ticket can be restored until a person empties it.

use serde_json::json;
use waypoint_api::Ticket;

use super::key_of;
use crate::rules::position;
use crate::service::{Entity, find_ticket, find_ticket_any, require_human};
use crate::store::TicketQuery;
use crate::{ActorCtx, Error, Loaded, Result, Workspace};

impl Workspace {
    /// Sends a ticket to the trash. Only a human deletes, from the application.
    pub fn delete_ticket(&self, ctx: &ActorCtx, key: &str) -> Result<()> {
        require_human(ctx, "delete a ticket")?;
        self.write(|tx| {
            let mut ticket = find_ticket(tx, key)?;
            ticket.deleted_at = Some(self.now());
            tx.update_ticket(&ticket)?;
            self.log(tx, ctx, Entity::ticket(&ticket), "ticket.deleted", json!({}))
        })
    }

    pub fn restore_ticket(&self, ctx: &ActorCtx, key: &str) -> Result<Ticket> {
        require_human(ctx, "restore a ticket")?;
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let mut ticket = find_ticket_any(tx, key)?;
            if ticket.deleted_at.is_none() {
                return Err(Error::Conflict(format!("{} is not in the trash", key_of(tx, &ticket)?)));
            }
            ticket.deleted_at = None;
            let mut payload = json!({});
            // Its status may have been archived while it sat in the trash: a ticket there would vanish from
            // the board, so it comes back in the default status of the same category.
            let status = loaded.status(&ticket.status_id)?;
            if status.archived_at.is_some() {
                let target = loaded.default_status(status.category)?;
                payload = json!({ "status": { "from": status.name, "to": target.name } });
                ticket.status_id = target.id.clone();
                ticket.position =
                    position::after(tx.last_position(ticket.project_id.as_deref(), &target.id)?.as_deref());
            }
            ticket.updated_at = self.now();
            tx.update_ticket(&ticket)?;
            self.log(tx, ctx, Entity::ticket(&ticket), "ticket.restored", payload)?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    /// Empties the trash for good. Returns how many tickets were removed.
    pub fn empty_trash(&self, ctx: &ActorCtx) -> Result<u32> {
        require_human(ctx, "empty the trash")?;
        self.write(|tx| {
            let deleted = tx.list_tickets(&TicketQuery {
                only_deleted: true,
                include_deleted: true,
                ..Default::default()
            })?;
            for row in &deleted {
                tx.hard_delete_ticket(&row.ticket.id)?;
            }
            self.log(
                tx,
                ctx,
                Entity::config("trash", "trash"),
                "trash.emptied",
                json!({ "count": deleted.len() }),
            )?;
            Ok(deleted.len() as u32)
        })
    }
}
