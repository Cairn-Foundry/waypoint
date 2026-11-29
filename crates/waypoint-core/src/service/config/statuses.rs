// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The statuses, each in one of the six fixed categories, in the order of the board.

use serde_json::json;
use waypoint_api::{NewStatus, Status, StatusPatch};

use super::{LIMITS, check_color};
use crate::rules::position;
use crate::service::{Entity, clean_text, require_human};
use crate::{ActorCtx, Error, Result, Workspace, new_id};

impl Workspace {
    pub fn create_status(&self, ctx: &ActorCtx, input: NewStatus) -> Result<Status> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let statuses = tx.statuses()?;
            let name = clean_text("name", &input.name, 40, true)?;
            let in_category: Vec<&Status> = statuses
                .iter()
                .filter(|s| s.category == input.category && s.archived_at.is_none())
                .collect();
            if in_category.len() as u32 >= LIMITS.statuses_per_category {
                return Err(Error::invalid(
                    "category",
                    format!("{} statuses per category at most", LIMITS.statuses_per_category),
                ));
            }
            if statuses
                .iter()
                .any(|s| s.archived_at.is_none() && s.name.to_lowercase() == name.to_lowercase())
            {
                return Err(Error::invalid("name", "a status already has this name"));
            }
            // A new status lands at the end of its category, before the first status of the next one. The
            // archived ones count, as `move_status` counts them: a restored status never ties with the new one.
            let after = statuses
                .iter()
                .filter(|s| s.category == input.category)
                .map(|s| s.position.as_str())
                .max()
                .map(str::to_owned)
                .or_else(|| {
                    statuses
                        .iter()
                        .filter(|s| s.category < input.category)
                        .map(|s| s.position.as_str())
                        .max()
                        .map(str::to_owned)
                });
            let before = statuses
                .iter()
                .filter(|s| s.category > input.category && after.as_deref().is_none_or(|a| s.position.as_str() > a))
                .map(|s| s.position.as_str())
                .min();
            let status = Status {
                id: new_id(),
                category: input.category,
                name,
                color: check_color(input.color.as_deref())?,
                position: position::between(after.as_deref(), before),
                is_default: in_category.is_empty(),
                archived_at: None,
            };
            tx.upsert_status(&status)?;
            self.log(
                tx,
                ctx,
                Entity::config("status", &status.id),
                "status.created",
                json!({ "name": status.name, "category": status.category }),
            )?;
            Ok(status)
        })
    }

    pub fn update_status(&self, ctx: &ActorCtx, id: &str, patch: StatusPatch) -> Result<Status> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let statuses = tx.statuses()?;
            let mut status = statuses
                .iter()
                .find(|s| s.id == id)
                .cloned()
                .ok_or_else(|| Error::not_found(format!("status `{id}`")))?;
            if let Some(name) = patch.name {
                let name = clean_text("name", &name, 40, true)?;
                if statuses.iter().any(|s| {
                    s.id != status.id && s.archived_at.is_none() && s.name.to_lowercase() == name.to_lowercase()
                }) {
                    return Err(Error::invalid("name", "a status already has this name"));
                }
                status.name = name;
            }
            if let Some(color) = patch.color {
                status.color = check_color(Some(&color))?;
            }
            if let Some(archived) = patch.archived {
                if archived && status.archived_at.is_none() {
                    let others = statuses
                        .iter()
                        .filter(|s| s.id != status.id && s.category == status.category && s.archived_at.is_none())
                        .count();
                    if others == 0 {
                        return Err(Error::Conflict("a category always keeps at least one status".into()));
                    }
                    let used = tx.list_tickets(&crate::store::TicketQuery {
                        status_id: Some(status.id.clone()),
                        ..Default::default()
                    })?;
                    if !used.is_empty() {
                        return Err(Error::Conflict(format!(
                            "{} tickets are in this status: move them first",
                            used.len()
                        )));
                    }
                    status.archived_at = Some(self.now());
                    if status.is_default {
                        status.is_default = false;
                        if let Some(next) = statuses
                            .iter()
                            .find(|s| s.id != status.id && s.category == status.category && s.archived_at.is_none())
                        {
                            let mut next = next.clone();
                            next.is_default = true;
                            tx.upsert_status(&next)?;
                        }
                    }
                } else if !archived && status.archived_at.is_some() {
                    if statuses.iter().any(|s| {
                        s.id != status.id
                            && s.archived_at.is_none()
                            && s.name.to_lowercase() == status.name.to_lowercase()
                    }) {
                        return Err(Error::invalid("name", "a status already has this name"));
                    }
                    let active = statuses
                        .iter()
                        .filter(|s| s.category == status.category && s.archived_at.is_none() && s.id != status.id)
                        .count();
                    if active as u32 >= LIMITS.statuses_per_category {
                        return Err(Error::invalid(
                            "archived",
                            format!("{} statuses per category at most", LIMITS.statuses_per_category),
                        ));
                    }
                    status.archived_at = None;
                }
            }
            if patch.is_default == Some(true) && status.archived_at.is_none() && !status.is_default {
                for other in statuses
                    .iter()
                    .filter(|s| s.category == status.category && s.is_default && s.id != status.id)
                {
                    let mut other = other.clone();
                    other.is_default = false;
                    tx.upsert_status(&other)?;
                }
                status.is_default = true;
            }
            tx.upsert_status(&status)?;
            self.log(
                tx,
                ctx,
                Entity::config("status", &status.id),
                "status.updated",
                json!({ "name": status.name }),
            )?;
            Ok(status)
        })
    }

    /// Moves a status inside its category: the categories themselves never reorder.
    pub fn move_status(&self, ctx: &ActorCtx, id: &str, after: Option<&str>) -> Result<Status> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let mut statuses = tx.statuses()?;
            statuses.sort_by(|a, b| a.position.cmp(&b.position));
            let mut status = statuses
                .iter()
                .find(|s| s.id == id)
                .cloned()
                .ok_or_else(|| Error::not_found(format!("status `{id}`")))?;
            let siblings: Vec<&Status> = statuses
                .iter()
                .filter(|s| s.category == status.category && s.id != status.id)
                .collect();
            let index = match after {
                None => 0,
                Some(after) => siblings
                    .iter()
                    .position(|s| s.id == after)
                    .map(|i| i + 1)
                    .ok_or_else(|| Error::invalid("after", "not a status of the same category"))?,
            };
            let lower = if index == 0 {
                statuses
                    .iter()
                    .filter(|s| s.category < status.category)
                    .map(|s| s.position.clone())
                    .max()
            } else {
                Some(siblings[index - 1].position.clone())
            };
            let upper = siblings.get(index).map(|s| s.position.clone()).or_else(|| {
                statuses
                    .iter()
                    .filter(|s| s.category > status.category)
                    .map(|s| s.position.clone())
                    .min()
            });
            status.position = position::between(lower.as_deref(), upper.as_deref());
            tx.upsert_status(&status)?;
            self.log(tx, ctx, Entity::config("status", &status.id), "status.moved", json!({}))?;
            Ok(status)
        })
    }
}
