// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The acceptance criteria and subtasks of a ticket.

use serde_json::json;
use waypoint_api::{ChecklistItem, ChecklistKind, Ticket};

use crate::rules::position;
use crate::service::{Entity, clean_text, find_ticket};
use crate::store::{TicketRow, Tx};
use crate::{ActorCtx, Error, Result, Workspace, new_id};

impl Workspace {
    pub fn add_checklist_item(&self, ctx: &ActorCtx, key: &str, kind: ChecklistKind, text: &str) -> Result<Ticket> {
        let id = self.write(|tx| {
            let ticket = find_ticket(tx, key)?;
            self.append_checklist_item(tx, ctx, &ticket, kind, text)?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    /// Appends one item at the end of the checklist of `ticket`, inside the caller's transaction.
    pub(super) fn append_checklist_item(
        &self,
        tx: &mut dyn Tx,
        ctx: &ActorCtx,
        ticket: &TicketRow,
        kind: ChecklistKind,
        text: &str,
    ) -> Result<()> {
        let items = tx.checklist(&ticket.id)?;
        let item = ChecklistItem {
            id: new_id(),
            kind,
            text: clean_text("text", text, 1000, true)?,
            checked: false,
            position: position::after(items.iter().map(|i| i.position.as_str()).max()),
        };
        tx.upsert_checklist_item(&ticket.id, &item)?;
        self.log(
            tx,
            ctx,
            Entity::ticket(ticket),
            "checklist.added",
            json!({ "kind": kind, "text": item.text }),
        )
    }

    /// Edits, checks or moves a checklist item. `key` must be the ticket that holds it.
    pub fn update_checklist_item(
        &self,
        ctx: &ActorCtx,
        key: &str,
        item_id: &str,
        text: Option<&str>,
        checked: Option<bool>,
        after: Option<Option<&str>>,
    ) -> Result<Ticket> {
        let id = self.write(|tx| {
            let ticket = find_ticket(tx, key)?;
            let items = tx.checklist(&ticket.id)?;
            let mut item = items
                .iter()
                .find(|i| i.id == item_id)
                .cloned()
                .ok_or_else(|| Error::not_found(format!("checklist item `{item_id}` on this ticket")))?;
            if let Some(text) = text {
                let text = clean_text("text", text, 1000, true)?;
                if text != item.text {
                    self.log(
                        tx,
                        ctx,
                        Entity::ticket(&ticket),
                        "checklist.edited",
                        json!({ "text": text, "previous": item.text }),
                    )?;
                    item.text = text;
                }
            }
            if let Some(checked) = checked
                && checked != item.checked
            {
                item.checked = checked;
                self.log(
                    tx,
                    ctx,
                    Entity::ticket(&ticket),
                    if checked {
                        "checklist.checked"
                    } else {
                        "checklist.unchecked"
                    },
                    json!({ "text": item.text }),
                )?;
            }
            if let Some(after) = after {
                let mut others: Vec<&ChecklistItem> = items.iter().filter(|i| i.id != item.id).collect();
                others.sort_by(|a, b| a.position.cmp(&b.position));
                let index = match after {
                    None => 0,
                    Some(after) => others
                        .iter()
                        .position(|i| i.id == after)
                        .map(|i| i + 1)
                        .ok_or_else(|| Error::invalid("after", "not an item of this ticket"))?,
                };
                let lower = index
                    .checked_sub(1)
                    .and_then(|i| others.get(i))
                    .map(|i| i.position.as_str());
                let upper = others.get(index).map(|i| i.position.as_str());
                item.position = position::between(lower, upper);
                self.log(
                    tx,
                    ctx,
                    Entity::ticket(&ticket),
                    "checklist.moved",
                    json!({ "text": item.text }),
                )?;
            }
            tx.upsert_checklist_item(&ticket.id, &item)?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    pub fn remove_checklist_item(&self, ctx: &ActorCtx, key: &str, item_id: &str) -> Result<Ticket> {
        let id = self.write(|tx| {
            let ticket = find_ticket(tx, key)?;
            let item = tx
                .checklist(&ticket.id)?
                .into_iter()
                .find(|i| i.id == item_id)
                .ok_or_else(|| Error::not_found(format!("checklist item `{item_id}` on this ticket")))?;
            tx.delete_checklist_item(item_id)?;
            self.log(
                tx,
                ctx,
                Entity::ticket(&ticket),
                "checklist.removed",
                json!({ "text": item.text }),
            )?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }
}
