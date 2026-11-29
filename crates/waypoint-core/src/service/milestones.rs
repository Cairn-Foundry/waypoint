// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Milestones: deliverable increments of a project, with a goal, optional dates and a progress.

use serde_json::json;
use waypoint_api::{Milestone, MilestonePatch, MilestoneState, NewMilestone};

use super::{Entity, clean_text, find_project, require_human};
use crate::rules::{NAME_MAX, TEXT_MAX, is_valid_date, position};
use crate::store::{MilestoneRow, TicketQuery, Tx};
use crate::{ActorCtx, Error, Result, Workspace, new_id};

fn check_dates(start: Option<&str>, target: Option<&str>) -> Result<()> {
    for (field, date) in [("start_date", start), ("target_date", target)] {
        if let Some(date) = date
            && !is_valid_date(date)
        {
            return Err(Error::invalid(field, "expected a date YYYY-MM-DD"));
        }
    }
    if let (Some(start), Some(target)) = (start, target)
        && start > target
    {
        return Err(Error::invalid(
            "target_date",
            "the target date comes after the start date",
        ));
    }
    Ok(())
}

/// A date as given, trimmed; an empty one means no date.
fn blank_to_none(date: Option<String>) -> Option<String> {
    date.map(|d| d.trim().to_owned()).filter(|d| !d.is_empty())
}

fn find_milestone(tx: &dyn Tx, id: &str) -> Result<MilestoneRow> {
    tx.milestones(None)?
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| Error::not_found(format!("milestone `{id}`")))
}

/// A milestone of a project by id or name (any case).
pub(crate) fn resolve_milestone(tx: &dyn Tx, project_id: &str, wanted: &str) -> Result<MilestoneRow> {
    let wanted = wanted.trim();
    let milestones = tx.milestones(Some(project_id))?;
    milestones
        .iter()
        .find(|m| m.id == wanted)
        .or_else(|| {
            milestones
                .iter()
                .find(|m| m.archived_at.is_none() && m.name.to_lowercase() == wanted.to_lowercase())
        })
        .cloned()
        .ok_or_else(|| Error::invalid("milestone", format!("no milestone `{wanted}` in this project")))
}

/// Same as [`resolve_milestone`] for a ticket to join: an archived milestone takes no ticket.
pub(crate) fn resolve_open_milestone(tx: &dyn Tx, project_id: &str, wanted: &str) -> Result<MilestoneRow> {
    let milestone = resolve_milestone(tx, project_id, wanted)?;
    if milestone.archived_at.is_some() {
        return Err(Error::invalid(
            "milestone",
            format!("the milestone `{}` is archived", milestone.name),
        ));
    }
    Ok(milestone)
}

impl Workspace {
    pub fn create_milestone(&self, ctx: &ActorCtx, input: NewMilestone) -> Result<Milestone> {
        let name = clean_text("name", &input.name, NAME_MAX, true)?;
        let goal = clean_text("goal", input.goal.as_deref().unwrap_or(""), TEXT_MAX, false)?;
        let start = blank_to_none(input.start_date);
        let target = blank_to_none(input.target_date);
        check_dates(start.as_deref(), target.as_deref())?;
        let id = self.write(|tx| {
            let project = find_project(tx, &input.project)?;
            let existing = tx.milestones(Some(&project.id))?;
            if existing
                .iter()
                .any(|m| m.archived_at.is_none() && m.name.to_lowercase() == name.to_lowercase())
            {
                return Err(Error::invalid(
                    "name",
                    "the project already has a milestone with this name",
                ));
            }
            let milestone = MilestoneRow {
                id: new_id(),
                project_id: project.id.clone(),
                name: name.clone(),
                goal: goal.clone(),
                start_date: start.clone(),
                target_date: target.clone(),
                state: MilestoneState::Planned,
                position: position::after(existing.iter().map(|m| m.position.as_str()).max()),
                archived_at: None,
            };
            tx.upsert_milestone(&milestone)?;
            self.log(
                tx,
                ctx,
                Entity {
                    kind: "milestone",
                    id: &milestone.id,
                    ticket_id: None,
                    project_id: Some(&project.id),
                },
                "milestone.created",
                json!({ "name": milestone.name }),
            )?;
            Ok(milestone.id)
        })?;
        self.milestone_view(&id)
    }

    pub fn update_milestone(&self, ctx: &ActorCtx, id: &str, patch: MilestonePatch) -> Result<Milestone> {
        self.write(|tx| {
            let mut milestone = find_milestone(tx, id)?;
            let mut changes = serde_json::Map::new();
            if let Some(name) = patch.name {
                let name = clean_text("name", &name, NAME_MAX, true)?;
                if tx.milestones(Some(&milestone.project_id))?.iter().any(|m| {
                    m.id != milestone.id && m.archived_at.is_none() && m.name.to_lowercase() == name.to_lowercase()
                }) {
                    return Err(Error::invalid(
                        "name",
                        "the project already has a milestone with this name",
                    ));
                }
                changes.insert("name".into(), json!(name));
                milestone.name = name;
            }
            if let Some(goal) = patch.goal {
                milestone.goal = clean_text("goal", &goal, TEXT_MAX, false)?;
                changes.insert("goal".into(), json!(true));
            }
            if let Some(start) = patch.start_date {
                milestone.start_date = blank_to_none(start);
                changes.insert("start_date".into(), json!(milestone.start_date));
            }
            if let Some(target) = patch.target_date {
                milestone.target_date = blank_to_none(target);
                changes.insert("target_date".into(), json!(milestone.target_date));
            }
            check_dates(milestone.start_date.as_deref(), milestone.target_date.as_deref())?;
            if let Some(state) = patch.state {
                changes.insert("state".into(), json!(state));
                milestone.state = state;
            }
            tx.upsert_milestone(&milestone)?;
            self.log(
                tx,
                ctx,
                Entity {
                    kind: "milestone",
                    id: &milestone.id,
                    ticket_id: None,
                    project_id: Some(&milestone.project_id),
                },
                "milestone.updated",
                serde_json::Value::Object(changes),
            )?;
            Ok(())
        })?;
        self.milestone_view(id)
    }

    /// Archives a milestone; its tickets stay, without milestone.
    pub fn archive_milestone(&self, ctx: &ActorCtx, id: &str, archived: bool) -> Result<Milestone> {
        require_human(ctx, "archive a milestone")?;
        self.write(|tx| {
            let mut milestone = find_milestone(tx, id)?;
            // Asked twice, the second asks nothing: the history tells only real changes.
            if milestone.archived_at.is_some() == archived {
                return Ok(());
            }
            // A restored milestone takes its name back only if no active one took it meanwhile.
            if !archived
                && milestone.archived_at.is_some()
                && tx.milestones(Some(&milestone.project_id))?.iter().any(|m| {
                    m.id != milestone.id
                        && m.archived_at.is_none()
                        && m.name.to_lowercase() == milestone.name.to_lowercase()
                })
            {
                return Err(Error::invalid(
                    "name",
                    "the project already has a milestone with this name",
                ));
            }
            milestone.archived_at = if archived {
                milestone.archived_at.or_else(|| Some(self.now()))
            } else {
                None
            };
            tx.upsert_milestone(&milestone)?;
            if archived {
                let query = TicketQuery {
                    milestone_id: Some(milestone.id.clone()),
                    include_deleted: true,
                    ..Default::default()
                };
                for mut row in tx.list_tickets(&query)?.into_iter().map(|row| row.ticket) {
                    row.milestone_id = None;
                    row.updated_at = self.now();
                    tx.update_ticket(&row)?;
                    self.log(
                        tx,
                        ctx,
                        Entity::ticket(&row),
                        "ticket.updated",
                        json!({ "milestone": { "from": milestone.id, "to": null } }),
                    )?;
                }
            }
            self.log(
                tx,
                ctx,
                Entity {
                    kind: "milestone",
                    id,
                    ticket_id: None,
                    project_id: Some(&milestone.project_id),
                },
                if archived {
                    "milestone.archived"
                } else {
                    "milestone.restored"
                },
                json!({}),
            )?;
            Ok(())
        })?;
        self.milestone_view(id)
    }

    /// Moves a milestone after another of the same project (`None`: first).
    pub fn move_milestone(&self, ctx: &ActorCtx, id: &str, after: Option<&str>) -> Result<Milestone> {
        self.write(|tx| {
            let mut milestone = find_milestone(tx, id)?;
            let mut siblings: Vec<MilestoneRow> = tx
                .milestones(Some(&milestone.project_id))?
                .into_iter()
                .filter(|m| m.id != id)
                .collect();
            siblings.sort_by(|a, b| a.position.cmp(&b.position));
            let index = match after {
                None => 0,
                Some(after) => siblings
                    .iter()
                    .position(|m| m.id == after)
                    .map(|i| i + 1)
                    .ok_or_else(|| Error::invalid("after", "not a milestone of the same project"))?,
            };
            let lower = index
                .checked_sub(1)
                .and_then(|i| siblings.get(i))
                .map(|m| m.position.as_str());
            let upper = siblings.get(index).map(|m| m.position.as_str());
            milestone.position = position::between(lower, upper);
            tx.upsert_milestone(&milestone)?;
            self.log(
                tx,
                ctx,
                Entity {
                    kind: "milestone",
                    id,
                    ticket_id: None,
                    project_id: Some(&milestone.project_id),
                },
                "milestone.moved",
                json!({}),
            )?;
            Ok(())
        })?;
        self.milestone_view(id)
    }
}
