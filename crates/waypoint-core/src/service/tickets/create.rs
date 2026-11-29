// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Creating tickets: the quick capture into the Inbox and the batch of a project, with local references.

use serde_json::json;
use waypoint_api::{CaptureInput, Category, ChecklistItem, ChecklistKind, NewTicket, Priority, Status, Ticket};

use super::{apply_fields, next_number, resolve_label};
use crate::rules::{TEXT_MAX, TITLE_MAX, creates_cycle, position, split_capture_title};
use crate::service::milestones::resolve_open_milestone;
use crate::service::{Entity, clean_text, find_project, find_ticket, require_open};
use crate::store::TicketRow;
use crate::{ActorCtx, Error, Loaded, Result, Workspace, new_id};

impl Workspace {
    /// Quick capture: a title, maybe `#KEY`, into the triage status. Returns the new ticket.
    pub fn capture(&self, ctx: &ActorCtx, input: CaptureInput) -> Result<Ticket> {
        let description = clean_text("note", input.note.as_deref().unwrap_or(""), TEXT_MAX, false)?;
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            // A project chosen outright leaves the title whole; otherwise a `#KEY` of a real project files it.
            let (title, mut project) = match input.project.as_deref() {
                Some(key) => {
                    let project = find_project(tx, key)?;
                    require_open(&project)?;
                    (input.title.clone(), Some(project))
                }
                None => {
                    let projects: Vec<_> = tx.projects()?.into_iter().filter(|p| p.archived_at.is_none()).collect();
                    let (title, tagged) =
                        split_capture_title(&input.title, |key| projects.iter().any(|p| p.key == key));
                    (
                        title,
                        tagged.and_then(|key| projects.into_iter().find(|p| p.key == key)),
                    )
                }
            };
            let title = clean_text("title", &title, TITLE_MAX, true)?;
            let status = loaded.default_status(Category::Triage)?.clone();
            let kind = match project.as_ref().and_then(|p| p.default_type_id.clone()) {
                Some(id) => loaded
                    .types
                    .iter()
                    .find(|t| t.id == id && t.archived_at.is_none())
                    .or(loaded.first_type().ok())
                    .cloned(),
                None => loaded.first_type().ok().cloned(),
            }
            .ok_or_else(|| Error::Conflict("no ticket type is configured".into()))?;
            let number = next_number(tx, project.as_mut())?;
            let project_id = project.as_ref().map(|p| p.id.clone());
            let now = self.now();
            let ticket = TicketRow {
                id: new_id(),
                project_id: project_id.clone(),
                number,
                title: title.clone(),
                description: description.clone(),
                type_id: kind.id,
                status_id: status.id.clone(),
                priority: Priority::None,
                milestone_id: None,
                repository_id: None,
                blocked_manual: false,
                blocked_reason: None,
                position: position::after(tx.last_position(project_id.as_deref(), &status.id)?.as_deref()),
                created_by: ctx.actor_id.clone(),
                created_at: now.clone(),
                updated_at: now.clone(),
                status_changed_at: now,
                started_at: None,
                completed_at: None,
                deleted_at: None,
            };
            tx.insert_ticket(&ticket)?;
            self.log(
                tx,
                ctx,
                Entity::ticket(&ticket),
                "ticket.created",
                json!({ "title": ticket.title, "via": "capture" }),
            )?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    /// Creates tickets in one transaction: all or none. `depends_on` takes keys or `#n` references to the batch.
    pub fn create_tickets(&self, ctx: &ActorCtx, project: &str, inputs: Vec<NewTicket>) -> Result<Vec<Ticket>> {
        if inputs.is_empty() {
            return Err(Error::invalid("tickets", "at least one ticket"));
        }
        if inputs.len() > 200 {
            return Err(Error::invalid("tickets", "200 tickets per call at most"));
        }
        let ids = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let mut project = find_project(tx, project)?;
            require_open(&project)?;
            let mut created: Vec<TicketRow> = Vec::new();
            let mut pending_status: Vec<Option<Status>> = Vec::new();
            for (index, input) in inputs.iter().enumerate() {
                let prefix = if inputs.len() > 1 {
                    format!("tickets[{index}].")
                } else {
                    String::new()
                };
                let at = |field: &str| format!("{prefix}{field}");
                let relabel = |error: Error, field: &str| match error {
                    Error::Validation(issues) => Error::Validation(
                        issues
                            .into_iter()
                            .map(|mut i| {
                                i.field = format!("{prefix}{}", if i.field.is_empty() { field } else { &i.field });
                                i
                            })
                            .collect(),
                    ),
                    other => other,
                };
                let title = clean_text(&at("title"), &input.title, TITLE_MAX, true)?;
                let kind = match input.r#type.as_deref() {
                    Some(wanted) => loaded.resolve_type(wanted).map_err(|e| relabel(e, "type"))?.clone(),
                    None => project
                        .default_type_id
                        .as_deref()
                        .and_then(|id| loaded.types.iter().find(|t| t.id == id && t.archived_at.is_none()))
                        .map_or_else(|| loaded.first_type().cloned(), |t| Ok(t.clone()))?,
                };
                let status = match input.status.as_deref() {
                    Some(wanted) => loaded.resolve_status(wanted).map_err(|e| relabel(e, "status"))?.clone(),
                    None => loaded.default_status(Category::Draft)?.clone(),
                };
                let milestone_id = match input.milestone.as_deref().filter(|m| !m.trim().is_empty()) {
                    Some(wanted) => Some(
                        resolve_open_milestone(tx, &project.id, wanted)
                            .map_err(|e| relabel(e, "milestone"))?
                            .id,
                    ),
                    None => None,
                };
                let repositories = tx.repositories()?;
                let repository_id = match input.repository.as_deref().filter(|r| !r.trim().is_empty()) {
                    Some(wanted) => Some(
                        repositories
                            .iter()
                            .find(|r| {
                                r.project_id == project.id
                                    && (r.id == wanted || r.name.eq_ignore_ascii_case(wanted.trim()))
                            })
                            .map(|r| r.id.clone())
                            .ok_or_else(|| {
                                Error::invalid(at("repository"), format!("no repository `{wanted}` in this project"))
                            })?,
                    ),
                    // A project with a single repository targets it by default.
                    None => {
                        let mine: Vec<_> = repositories.iter().filter(|r| r.project_id == project.id).collect();
                        (mine.len() == 1).then(|| mine[0].id.clone())
                    }
                };
                let description = match &input.description {
                    Some(text) => clean_text(&at("description"), text, TEXT_MAX, false)?,
                    None => kind.template.clone(),
                };
                let number = next_number(tx, Some(&mut project))?;
                let now = self.now();
                // Created in draft first; the requested status is entered once everything is attached.
                let draft = loaded
                    .default_status(if status.category == Category::Triage {
                        Category::Triage
                    } else {
                        Category::Draft
                    })?
                    .clone();
                let ticket = TicketRow {
                    id: new_id(),
                    project_id: Some(project.id.clone()),
                    number,
                    title,
                    description,
                    type_id: kind.id.clone(),
                    status_id: draft.id.clone(),
                    priority: input.priority.unwrap_or(Priority::None),
                    milestone_id,
                    repository_id,
                    blocked_manual: false,
                    blocked_reason: None,
                    position: position::after(tx.last_position(Some(&project.id), &draft.id)?.as_deref()),
                    created_by: ctx.actor_id.clone(),
                    created_at: now.clone(),
                    updated_at: now.clone(),
                    status_changed_at: now.clone(),
                    started_at: None,
                    completed_at: None,
                    deleted_at: None,
                };
                tx.insert_ticket(&ticket)?;
                let mut last: Option<String> = None;
                for (kind, items) in [
                    (ChecklistKind::Criterion, &input.acceptance_criteria),
                    (ChecklistKind::Subtask, &input.subtasks),
                ] {
                    for text in items.iter().flatten() {
                        let text = clean_text(
                            &at(if kind == ChecklistKind::Criterion {
                                "acceptance_criteria"
                            } else {
                                "subtasks"
                            }),
                            text,
                            1000,
                            true,
                        )?;
                        let place = position::after(last.as_deref());
                        last = Some(place.clone());
                        tx.upsert_checklist_item(
                            &ticket.id,
                            &ChecklistItem {
                                id: new_id(),
                                kind,
                                text,
                                checked: false,
                                position: place,
                            },
                        )?;
                    }
                }
                for label in input.labels.iter().flatten() {
                    let id =
                        resolve_label(self, tx, ctx, Some(&project.id), label).map_err(|e| relabel(e, "labels"))?;
                    tx.insert_ticket_label(&ticket.id, &id)?;
                }
                for handle in input.assignees.iter().flatten() {
                    let actor = loaded
                        .actor(handle)
                        .ok_or_else(|| Error::invalid(at("assignees"), format!("unknown actor `{handle}`")))?;
                    tx.insert_assignee(&ticket.id, &actor.id, &ctx.actor_id, &now)?;
                }
                if let Some(values) = &input.custom_fields {
                    apply_fields(tx, &loaded, &ticket.id, &ticket.type_id, values, &prefix)?;
                }
                self.log(
                    tx,
                    ctx,
                    Entity::ticket(&ticket),
                    "ticket.created",
                    json!({ "title": ticket.title }),
                )?;
                created.push(ticket);
                pending_status.push((status.id != draft.id).then_some(status));
            }
            // Dependencies resolve once every ticket of the batch exists, so `#3` may point forward.
            for (index, input) in inputs.iter().enumerate() {
                for reference in input.depends_on.iter().flatten() {
                    let reference = reference.trim();
                    let target = if let Some(local) = reference.strip_prefix('#') {
                        let n: usize = local.parse().map_err(|_| {
                            Error::invalid(
                                format!("tickets[{index}].depends_on"),
                                format!("bad reference `{reference}`"),
                            )
                        })?;
                        created.get(n.wrapping_sub(1)).map(|t| t.id.clone()).ok_or_else(|| {
                            Error::invalid(
                                format!("tickets[{index}].depends_on"),
                                format!("`{reference}` is outside the batch"),
                            )
                        })?
                    } else {
                        find_ticket(tx, reference)
                            .map_err(|_| {
                                Error::invalid(
                                    format!("tickets[{index}].depends_on"),
                                    format!("unknown ticket `{reference}`"),
                                )
                            })?
                            .id
                    };
                    let edges = tx.all_dependencies()?;
                    if creates_cycle(&edges, &created[index].id, &target) {
                        return Err(Error::invalid(
                            format!("tickets[{index}].depends_on"),
                            format!("`{reference}` would create a dependency cycle"),
                        ));
                    }
                    if !edges.iter().any(|(a, b)| *a == created[index].id && *b == target) {
                        tx.insert_dependency(&created[index].id, &target)?;
                    }
                }
            }
            // The closed tickets first: one the batch starts may wait on them, whatever their order in the list.
            let mut pending: Vec<_> = created.iter_mut().zip(pending_status).collect();
            pending.sort_by_key(|(_, status)| !status.as_ref().is_some_and(|s| s.category.is_closed()));
            for (ticket, status) in pending {
                if let Some(status) = status {
                    self.change_status(tx, ctx, &loaded, ticket, &status, false, None)?;
                }
            }
            Ok(created.into_iter().map(|t| t.id).collect::<Vec<_>>())
        })?;
        ids.iter().map(|id| self.ticket_view(id)).collect()
    }
}
