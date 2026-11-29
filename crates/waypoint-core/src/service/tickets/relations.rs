// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What a ticket points to: its links and the tickets it depends on.

use serde_json::json;
use waypoint_api::{Link, LinkKind, Ticket};

use super::key_of;
use crate::rules::{creates_cycle, is_valid_url};
use crate::service::{Entity, clean_text, find_ticket, find_ticket_any};
use crate::{ActorCtx, Error, Result, Workspace, new_id};

impl Workspace {
    pub fn add_link(
        &self,
        ctx: &ActorCtx,
        key: &str,
        url: &str,
        kind: LinkKind,
        title: Option<&str>,
    ) -> Result<Ticket> {
        if !is_valid_url(url) {
            return Err(Error::invalid("url", "expected an http or https URL"));
        }
        let title = clean_text("title", title.unwrap_or(""), 200, false)?;
        let id = self.write(|tx| {
            let ticket = find_ticket(tx, key)?;
            if tx.links(&ticket.id)?.iter().any(|l| l.url == url.trim()) {
                return Err(Error::invalid("url", "this link is already attached"));
            }
            let link = Link {
                id: new_id(),
                kind,
                url: url.trim().to_owned(),
                title: title.clone(),
            };
            tx.insert_link(&ticket.id, &link)?;
            self.log(
                tx,
                ctx,
                Entity::ticket(&ticket),
                "link.added",
                json!({ "url": link.url, "kind": kind }),
            )?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    pub fn remove_link(&self, ctx: &ActorCtx, link_id: &str) -> Result<Ticket> {
        let id = self.write(|tx| {
            let ticket_id = tx
                .link_owner(link_id)?
                .ok_or_else(|| Error::not_found(format!("link `{link_id}`")))?;
            let ticket = find_ticket(tx, &ticket_id)?;
            tx.delete_link(link_id)?;
            self.log(tx, ctx, Entity::ticket(&ticket), "link.removed", json!({}))?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    /// `key` depends on `depends_on`. A cycle is refused.
    pub fn add_dependency(&self, ctx: &ActorCtx, key: &str, depends_on: &str) -> Result<Ticket> {
        let id = self.write(|tx| {
            let ticket = find_ticket(tx, key)?;
            let target = find_ticket(tx, depends_on)?;
            let edges = tx.all_dependencies()?;
            if creates_cycle(&edges, &ticket.id, &target.id) {
                return Err(Error::invalid("depends_on", "this dependency would create a cycle"));
            }
            if !edges.iter().any(|(a, b)| *a == ticket.id && *b == target.id) {
                tx.insert_dependency(&ticket.id, &target.id)?;
                let target_key = key_of(tx, &target)?;
                self.log(
                    tx,
                    ctx,
                    Entity::ticket(&ticket),
                    "dependency.added",
                    json!({ "depends_on": target_key }),
                )?;
            }
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    pub fn remove_dependency(&self, ctx: &ActorCtx, key: &str, depends_on: &str) -> Result<Ticket> {
        let id = self.write(|tx| {
            let ticket = find_ticket(tx, key)?;
            let target = find_ticket_any(tx, depends_on)?;
            // Removing a dependency that is not there changes nothing, so the history says nothing either.
            if !tx.dependencies(&ticket.id)?.contains(&target.id) {
                return Ok(ticket.id);
            }
            tx.delete_dependency(&ticket.id, &target.id)?;
            let target_key = key_of(tx, &target)?;
            self.log(
                tx,
                ctx,
                Entity::ticket(&ticket),
                "dependency.removed",
                json!({ "depends_on": target_key }),
            )?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }
}
