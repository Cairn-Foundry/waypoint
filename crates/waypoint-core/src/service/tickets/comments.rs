// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The comments of a ticket: add, edit, delete.

use serde_json::json;
use waypoint_api::Ticket;

use crate::rules::TEXT_MAX;
use crate::service::{Entity, clean_text, find_ticket, find_ticket_any, require_human};
use crate::{ActorCtx, Error, Result, Workspace};

impl Workspace {
    pub fn add_comment(&self, ctx: &ActorCtx, key: &str, body: &str) -> Result<Ticket> {
        let id = self.write(|tx| {
            let mut ticket = find_ticket(tx, key)?;
            self.insert_comment(tx, ctx, &ticket, body)?;
            ticket.updated_at = self.now();
            tx.update_ticket(&ticket)?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    /// Edits a comment; only its author may.
    pub fn edit_comment(&self, ctx: &ActorCtx, comment_id: &str, body: &str) -> Result<Ticket> {
        let body = clean_text("body", body, TEXT_MAX, true)?;
        let id = self.write(|tx| {
            let mut comment = tx
                .comment(comment_id)?
                .ok_or_else(|| Error::not_found(format!("comment `{comment_id}`")))?;
            if comment.author_id != ctx.actor_id {
                return Err(Error::Forbidden("only the author edits a comment".into()));
            }
            comment.body = body.clone();
            comment.edited_at = Some(self.now());
            tx.upsert_comment(&comment)?;
            let ticket = find_ticket_any(tx, &comment.ticket_id)?;
            self.log(
                tx,
                ctx,
                Entity::ticket(&ticket),
                "comment.edited",
                json!({ "comment_id": comment.id }),
            )?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    pub fn delete_comment(&self, ctx: &ActorCtx, comment_id: &str) -> Result<Ticket> {
        require_human(ctx, "delete a comment")?;
        let id = self.write(|tx| {
            let comment = tx
                .comment(comment_id)?
                .ok_or_else(|| Error::not_found(format!("comment `{comment_id}`")))?;
            if comment.author_id != ctx.actor_id {
                return Err(Error::Forbidden("only the author deletes a comment".into()));
            }
            tx.delete_comment(comment_id)?;
            let ticket = find_ticket_any(tx, &comment.ticket_id)?;
            self.log(
                tx,
                ctx,
                Entity::ticket(&ticket),
                "comment.deleted",
                json!({ "comment_id": comment_id }),
            )?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }
}
