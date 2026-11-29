// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The ticket types and their description templates.

use serde_json::json;
use waypoint_api::{NewTicketType, TicketType, TicketTypePatch};

use super::{LIMITS, check_color, last_position};
use crate::rules::position;
use crate::service::{Entity, clean_text, require_human};
use crate::{ActorCtx, Error, Result, Workspace, new_id};

impl Workspace {
    pub fn create_ticket_type(&self, ctx: &ActorCtx, input: NewTicketType) -> Result<TicketType> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let types = tx.ticket_types()?;
            if types.iter().filter(|t| t.archived_at.is_none()).count() as u32 >= LIMITS.ticket_types {
                return Err(Error::invalid(
                    "name",
                    format!("{} ticket types at most", LIMITS.ticket_types),
                ));
            }
            let name = clean_text("name", &input.name, 40, true)?;
            if types
                .iter()
                .any(|t| t.archived_at.is_none() && t.name.to_lowercase() == name.to_lowercase())
            {
                return Err(Error::invalid("name", "a type already has this name"));
            }
            let kind = TicketType {
                id: new_id(),
                name,
                icon: clean_text("icon", input.icon.as_deref().unwrap_or("circle"), 40, true)?,
                color: check_color(input.color.as_deref())?,
                template: clean_text("template", input.template.as_deref().unwrap_or(""), 20_000, false)?,
                position: position::after(last_position(types.iter().map(|t| t.position.as_str())).as_deref()),
                archived_at: None,
            };
            tx.upsert_ticket_type(&kind)?;
            self.log(
                tx,
                ctx,
                Entity::config("ticket_type", &kind.id),
                "ticket_type.created",
                json!({ "name": kind.name }),
            )?;
            Ok(kind)
        })
    }

    pub fn update_ticket_type(&self, ctx: &ActorCtx, id: &str, patch: TicketTypePatch) -> Result<TicketType> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let types = tx.ticket_types()?;
            let mut kind = types
                .iter()
                .find(|t| t.id == id)
                .cloned()
                .ok_or_else(|| Error::not_found(format!("ticket type `{id}`")))?;
            if let Some(name) = patch.name {
                let name = clean_text("name", &name, 40, true)?;
                if types
                    .iter()
                    .any(|t| t.id != kind.id && t.archived_at.is_none() && t.name.to_lowercase() == name.to_lowercase())
                {
                    return Err(Error::invalid("name", "a type already has this name"));
                }
                kind.name = name;
            }
            if let Some(icon) = patch.icon {
                kind.icon = clean_text("icon", &icon, 40, true)?;
            }
            if let Some(color) = patch.color {
                kind.color = check_color(Some(&color))?;
            }
            if let Some(template) = patch.template {
                kind.template = clean_text("template", &template, 20_000, false)?;
            }
            match patch.archived {
                Some(true) if kind.archived_at.is_none() => {
                    if types.iter().filter(|t| t.archived_at.is_none()).count() <= 1 {
                        return Err(Error::Conflict("at least one ticket type stays active".into()));
                    }
                    kind.archived_at = Some(self.now());
                }
                // A restore is a creation again: the same limit and the same unique active name.
                Some(false) if kind.archived_at.is_some() => {
                    if types.iter().filter(|t| t.archived_at.is_none()).count() as u32 >= LIMITS.ticket_types {
                        return Err(Error::invalid(
                            "archived",
                            format!("{} ticket types at most", LIMITS.ticket_types),
                        ));
                    }
                    if types.iter().any(|t| {
                        t.id != kind.id && t.archived_at.is_none() && t.name.to_lowercase() == kind.name.to_lowercase()
                    }) {
                        return Err(Error::invalid("name", "a type already has this name"));
                    }
                    kind.archived_at = None;
                }
                _ => {}
            }
            tx.upsert_ticket_type(&kind)?;
            self.log(
                tx,
                ctx,
                Entity::config("ticket_type", &kind.id),
                "ticket_type.updated",
                json!({ "name": kind.name }),
            )?;
            Ok(kind)
        })
    }
}
