// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The patch of a ticket, each changed field noted in its activity entry.

use serde_json::{Value, json};
use waypoint_api::{ChecklistKind, Ticket, TicketPatch};

use super::{apply_fields, key_of, next_number, resolve_label};
use crate::rules::{TEXT_MAX, TITLE_MAX, position, ticket_key};
use crate::service::milestones::resolve_open_milestone;
use crate::service::{Entity, clean_text, find_project, find_ticket, require_may_unassign, require_open};
use crate::{ActorCtx, Error, Loaded, Result, Workspace};

impl Workspace {
    pub fn update_ticket(&self, ctx: &ActorCtx, key: &str, patch: TicketPatch) -> Result<Ticket> {
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let mut ticket = find_ticket(tx, key)?;
            let before = ticket.clone();
            // Assignees and checklist items write entries of their own, so `changes` does not tell of them.
            let mut is_touched = false;
            let mut changes = serde_json::Map::new();
            fn note(changes: &mut serde_json::Map<String, Value>, field: &str, from: Value, to: Value) {
                if from != to {
                    changes.insert(field.to_owned(), json!({ "from": from, "to": to }));
                }
            }
            if let Some(title) = &patch.title {
                let title = clean_text("title", title, TITLE_MAX, true)?;
                note(&mut changes, "title", json!(ticket.title), json!(title));
                ticket.title = title;
            }
            if let Some(description) = &patch.description {
                let description = clean_text("description", description, TEXT_MAX, false)?;
                if description != ticket.description {
                    changes.insert("description".into(), json!({ "edited": true }));
                }
                ticket.description = description;
            }
            if let Some(wanted) = &patch.r#type {
                let kind = loaded.resolve_type(wanted)?;
                let previous = loaded.types.iter().find(|t| t.id == ticket.type_id);
                note(
                    &mut changes,
                    "type",
                    json!(previous.map(|t| t.name.clone())),
                    json!(kind.name),
                );
                // A description still equal to the old template says nothing yet; kept, it would differ from
                // the new template and pass the Definition of Ready. It takes the new template instead.
                if kind.id != ticket.type_id
                    && ticket.description.trim() == previous.map_or("", |t| t.template.trim())
                    && ticket.description != kind.template
                {
                    ticket.description = kind.template.clone();
                    changes.insert("description".into(), json!({ "edited": true }));
                }
                ticket.type_id = kind.id.clone();
            }
            if let Some(priority) = patch.priority {
                note(&mut changes, "priority", json!(ticket.priority), json!(priority));
                ticket.priority = priority;
            }
            if let Some(target) = &patch.project {
                let mut target = find_project(tx, target)?;
                if ticket.project_id.as_deref() != Some(target.id.as_str()) {
                    require_open(&target)?;
                    let old_key = key_of(tx, &ticket)?;
                    tx.insert_alias(&old_key, &ticket.id)?;
                    let old_project = ticket.project_id.clone();
                    ticket.number = next_number(tx, Some(&mut target))?;
                    ticket.project_id = Some(target.id.clone());
                    ticket.milestone_id = None;
                    let repositories = tx.repositories()?;
                    if !repositories
                        .iter()
                        .any(|r| Some(&r.id) == ticket.repository_id.as_ref() && r.project_id == target.id)
                    {
                        let mine: Vec<_> = repositories.iter().filter(|r| r.project_id == target.id).collect();
                        ticket.repository_id = (mine.len() == 1).then(|| mine[0].id.clone());
                    }
                    if let Some(old_project) = old_project {
                        for label in loaded
                            .labels
                            .iter()
                            .filter(|l| l.project_id.as_deref() == Some(old_project.as_str()))
                        {
                            tx.delete_ticket_label(&ticket.id, &label.id)?;
                        }
                    }
                    ticket.position =
                        position::after(tx.last_position(Some(&target.id), &ticket.status_id)?.as_deref());
                    changes.insert(
                        "project".into(),
                        json!({ "from": old_key, "to": ticket_key(Some(&target.key), ticket.number) }),
                    );
                }
            }
            if let Some(milestone) = &patch.milestone {
                let next = match milestone.as_deref().filter(|m| !m.trim().is_empty()) {
                    Some(wanted) => {
                        let project_id = ticket
                            .project_id
                            .clone()
                            .ok_or_else(|| Error::invalid("milestone", "the ticket has no project"))?;
                        Some(resolve_open_milestone(tx, &project_id, wanted)?)
                    }
                    None => None,
                };
                note(
                    &mut changes,
                    "milestone",
                    json!(ticket.milestone_id),
                    json!(next.as_ref().map(|m| m.id.clone())),
                );
                ticket.milestone_id = next.map(|m| m.id);
            }
            if let Some(repository) = &patch.repository {
                let next = match repository.as_deref().filter(|r| !r.trim().is_empty()) {
                    Some(wanted) => {
                        let project_id = ticket
                            .project_id
                            .clone()
                            .ok_or_else(|| Error::invalid("repository", "the ticket has no project"))?;
                        Some(
                            tx.repositories()?
                                .into_iter()
                                .find(|r| {
                                    r.project_id == project_id
                                        && (r.id == wanted || r.name.eq_ignore_ascii_case(wanted.trim()))
                                })
                                .ok_or_else(|| {
                                    Error::invalid("repository", format!("no repository `{wanted}` in this project"))
                                })?,
                        )
                    }
                    None => None,
                };
                note(
                    &mut changes,
                    "repository",
                    json!(ticket.repository_id),
                    json!(next.as_ref().map(|r| r.id.clone())),
                );
                ticket.repository_id = next.map(|r| r.id);
            }
            if let Some(blocked) = patch.blocked_manual {
                note(
                    &mut changes,
                    "blocked_manual",
                    json!(ticket.blocked_manual),
                    json!(blocked),
                );
                ticket.blocked_manual = blocked;
                if !blocked {
                    ticket.blocked_reason = None;
                }
            }
            if let Some(reason) = &patch.blocked_reason {
                let reason: Option<String> = reason
                    .as_deref()
                    .map(str::trim)
                    .filter(|r| !r.is_empty())
                    .map(|r| r.chars().take(500).collect());
                // A reason explains a block by hand: on any other ticket nobody would ever read it.
                if reason.is_some() && !ticket.blocked_manual {
                    return Err(Error::invalid(
                        "blocked_reason",
                        "only a ticket blocked by hand takes a reason",
                    ));
                }
                note(
                    &mut changes,
                    "blocked_reason",
                    json!(ticket.blocked_reason),
                    json!(reason),
                );
                ticket.blocked_reason = reason;
            }
            let now = self.now();
            for handle in patch.add_assignees.iter().flatten() {
                let actor = loaded
                    .actor(handle)
                    .ok_or_else(|| Error::invalid("add_assignees", format!("unknown actor `{handle}`")))?;
                if !tx.assignees(&ticket.id)?.contains(&actor.id) {
                    tx.insert_assignee(&ticket.id, &actor.id, &ctx.actor_id, &now)?;
                    is_touched = true;
                    self.log(
                        tx,
                        ctx,
                        Entity::ticket(&ticket),
                        "assignee.added",
                        json!({ "actor": actor.handle }),
                    )?;
                }
            }
            for handle in patch.remove_assignees.iter().flatten() {
                let actor = loaded
                    .actor(handle)
                    .ok_or_else(|| Error::invalid("remove_assignees", format!("unknown actor `{handle}`")))?;
                if tx.assignees(&ticket.id)?.contains(&actor.id) {
                    require_may_unassign(ctx, &actor.id)?;
                    tx.delete_assignee(&ticket.id, &actor.id)?;
                    is_touched = true;
                    self.log(
                        tx,
                        ctx,
                        Entity::ticket(&ticket),
                        "assignee.removed",
                        json!({ "actor": actor.handle }),
                    )?;
                }
            }
            for label in patch.add_labels.iter().flatten() {
                let id = resolve_label(self, tx, ctx, ticket.project_id.as_deref(), label)?;
                if !tx.ticket_labels(&ticket.id)?.contains(&id) {
                    tx.insert_ticket_label(&ticket.id, &id)?;
                    changes.insert(format!("label:{id}"), json!({ "added": true }));
                }
            }
            for label in patch.remove_labels.iter().flatten() {
                // Names repeat across projects: only a label this ticket carries can be the one meant.
                let carried = tx.ticket_labels(&ticket.id)?;
                let labels: Vec<_> = tx.labels()?.into_iter().filter(|l| carried.contains(&l.id)).collect();
                if let Some(found) = labels
                    .iter()
                    .find(|l| l.id == *label)
                    .or_else(|| labels.iter().find(|l| l.name.eq_ignore_ascii_case(label.trim())))
                {
                    tx.delete_ticket_label(&ticket.id, &found.id)?;
                    changes.insert(format!("label:{}", found.id), json!({ "removed": true }));
                }
            }
            let items = [
                (ChecklistKind::Criterion, &patch.add_acceptance_criteria),
                (ChecklistKind::Subtask, &patch.add_subtasks),
            ];
            for (kind, texts) in items {
                for text in texts.iter().flatten() {
                    self.append_checklist_item(tx, ctx, &ticket, kind, text)?;
                    is_touched = true;
                }
            }
            if let Some(values) = &patch.custom_fields {
                for key in apply_fields(tx, &loaded, &ticket.id, &ticket.type_id, values, "")? {
                    changes.insert(format!("field:{key}"), json!({ "edited": true }));
                }
            }
            // An idle patch writes nothing: `updated_at` also dates how long a ticket has been blocked.
            if !is_touched && changes.is_empty() && ticket == before {
                return Ok(ticket.id);
            }
            ticket.updated_at = now;
            tx.update_ticket(&ticket)?;
            if !changes.is_empty() {
                self.log(
                    tx,
                    ctx,
                    Entity::ticket(&ticket),
                    "ticket.updated",
                    Value::Object(changes),
                )?;
            }
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }
}
