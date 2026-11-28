// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Tickets: creation, edits, the workflow (DoR, claim, release), checklists, links, dependencies, comments.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};
use waypoint_api::{
    CaptureInput, Category, ChecklistItem, ChecklistKind, DorReport, FieldType, Link, LinkKind, MoveTicket, NewTicket,
    Priority, Status, Ticket, TicketPatch,
};

use super::config::INBOX_SEQ_KEY;
use super::milestones::resolve_milestone;
use super::projects::project_has_repositories;
use super::{Entity, clean_text, find_project, find_ticket, find_ticket_any, require_human};
use crate::rules::{
    self, DorInput, TEXT_MAX, TITLE_MAX, creates_cycle, evaluate_dor, field_applies, is_valid_url, position,
    split_capture_title, ticket_key, unmet_rules,
};
use crate::store::{CommentRow, ProjectRow, TicketQuery, TicketRow, Tx};
use crate::{ActorCtx, Error, Loaded, Result, Workspace, new_id};

/// The Definition of Ready of one ticket, read from the store.
pub(crate) fn dor_for(tx: &dyn Tx, loaded: &Loaded, ticket: &TicketRow) -> Result<DorReport> {
    let criteria = tx
        .checklist(&ticket.id)?
        .iter()
        .filter(|item| item.kind == ChecklistKind::Criterion)
        .count() as u32;
    let has_repositories = match &ticket.project_id {
        Some(project_id) => project_has_repositories(tx, project_id)?,
        None => false,
    };
    let values: HashMap<String, Value> = tx.field_values(&ticket.id)?.into_iter().collect();
    Ok(evaluate_dor(
        &DorInput {
            has_project: ticket.project_id.is_some(),
            description: &ticket.description,
            template: loaded
                .types
                .iter()
                .find(|t| t.id == ticket.type_id)
                .map_or("", |t| t.template.as_str()),
            criteria,
            project_has_repositories: has_repositories,
            has_repository: ticket.repository_id.is_some(),
            has_milestone: ticket.milestone_id.is_some(),
            type_id: &ticket.type_id,
            values: &values,
        },
        &loaded.settings.dor,
        &loaded.fields,
    ))
}

/// The dependencies of a ticket that are still open, by key: a deleted dependency no longer blocks.
pub(crate) fn open_dependencies(tx: &dyn Tx, loaded: &Loaded, ticket_id: &str) -> Result<Vec<String>> {
    let mut open = Vec::new();
    for id in tx.dependencies(ticket_id)? {
        if let Some(dependency) = tx.ticket(&id)?
            && dependency.deleted_at.is_none()
            && !loaded.category_of(&dependency.status_id).is_closed()
        {
            open.push(key_of(tx, &dependency)?);
        }
    }
    Ok(open)
}

pub(crate) fn key_of(tx: &dyn Tx, ticket: &TicketRow) -> Result<String> {
    let project_key = match &ticket.project_id {
        Some(id) => Some(find_project(tx, id)?.key),
        None => None,
    };
    Ok(ticket_key(project_key.as_deref(), ticket.number))
}

fn next_number(tx: &mut dyn Tx, project: Option<&mut ProjectRow>) -> Result<u32> {
    match project {
        Some(project) => {
            project.ticket_seq += 1;
            tx.upsert_project(project)?;
            Ok(project.ticket_seq)
        }
        None => {
            let stored = tx.setting(INBOX_SEQ_KEY)?.and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let next = stored.max(tx.max_inbox_number()?) + 1;
            tx.set_setting(INBOX_SEQ_KEY, &json!(next))?;
            Ok(next)
        }
    }
}

/// Resolves a label by id or name for a ticket of `project_id`; a new name creates a project label.
fn resolve_label(
    ws: &Workspace,
    tx: &mut dyn Tx,
    ctx: &ActorCtx,
    project_id: Option<&str>,
    wanted: &str,
) -> Result<String> {
    let wanted = wanted.trim();
    let labels = tx.labels()?;
    let usable = |label: &&waypoint_api::Label| label.project_id.is_none() || label.project_id.as_deref() == project_id;
    if let Some(label) = labels
        .iter()
        .filter(usable)
        .find(|l| l.id == wanted)
        .or_else(|| {
            labels
                .iter()
                .filter(usable)
                .find(|l| l.project_id.is_some() && l.name.eq_ignore_ascii_case(wanted))
        })
        .or_else(|| {
            labels
                .iter()
                .filter(usable)
                .find(|l| l.name.eq_ignore_ascii_case(wanted))
        })
    {
        return Ok(label.id.clone());
    }
    match project_id {
        Some(project_id) => Ok(ws.insert_label(tx, ctx, Some(project_id.to_owned()), wanted, None)?.id),
        None => Err(Error::invalid("labels", format!("unknown label `{wanted}`"))),
    }
}

/// Checks and stores custom field values; returns the keys that changed.
fn apply_fields(
    tx: &mut dyn Tx,
    loaded: &Loaded,
    ticket_id: &str,
    type_id: &str,
    values: &BTreeMap<String, Value>,
    prefix: &str,
) -> Result<Vec<String>> {
    let mut issues = crate::Issues::default();
    let mut normalized = Vec::new();
    for (key, value) in values {
        let field_name = format!("{prefix}custom_fields.{key}");
        let Some(field) = loaded.field_by_key(key).filter(|f| f.archived_at.is_none()) else {
            issues.push(field_name, "unknown custom field");
            continue;
        };
        if !field_applies(field, type_id) {
            issues.push(field_name, "this field does not apply to the ticket type");
            continue;
        }
        match rules::normalize_field_value(field, value) {
            Ok(Value::String(handle)) if field.field_type == FieldType::Actor => match loaded.actor(&handle) {
                Some(actor) => normalized.push((field.id.clone(), key.clone(), Value::String(actor.id.clone()))),
                None => issues.push(field_name, format!("unknown actor `{handle}`")),
            },
            Ok(value) => normalized.push((field.id.clone(), key.clone(), value)),
            Err(message) => issues.push(field_name, message),
        }
    }
    issues.finish()?;
    let current: HashMap<String, Value> = tx.field_values(ticket_id)?.into_iter().collect();
    let mut changed = Vec::new();
    for (field_id, key, value) in normalized {
        let next = (!value.is_null()).then_some(&value);
        if current.get(&field_id) != next {
            tx.set_field_value(ticket_id, &field_id, next)?;
            changed.push(key);
        }
    }
    Ok(changed)
}

impl Workspace {
    /// Moves a ticket into `target`, keeping its timestamps right and logging the change.
    fn enter_status(
        &self,
        tx: &mut dyn Tx,
        ctx: &ActorCtx,
        loaded: &Loaded,
        ticket: &mut TicketRow,
        target: &Status,
        is_forced: bool,
    ) -> Result<()> {
        if ticket.status_id == target.id {
            return Ok(());
        }
        let from = loaded.status(&ticket.status_id)?.clone();
        let now = self.now();
        ticket.status_id = target.id.clone();
        ticket.status_changed_at = now.clone();
        ticket.updated_at = now.clone();
        if target.category == Category::InProgress && ticket.started_at.is_none() {
            ticket.started_at = Some(now.clone());
        }
        if target.category.is_closed() {
            if !from.category.is_closed() {
                ticket.completed_at = Some(now);
            }
        } else {
            ticket.completed_at = None;
        }
        tx.update_ticket(ticket)?;
        self.log(
            tx,
            ctx,
            Entity::ticket(ticket),
            "ticket.status_changed",
            json!({ "from": from.name, "to": target.name, "from_category": from.category, "to_category": target.category, "forced": is_forced }),
        )
    }

    /// The checks of a status change: a project outside triage, the DoR before ready, a reason to cancel.
    #[allow(clippy::too_many_arguments)]
    fn change_status(
        &self,
        tx: &mut dyn Tx,
        ctx: &ActorCtx,
        loaded: &Loaded,
        ticket: &mut TicketRow,
        target: &Status,
        force: bool,
        reason: Option<&str>,
    ) -> Result<()> {
        if ticket.project_id.is_none() && target.category != Category::Triage {
            return Err(Error::invalid(
                "status",
                "a ticket without project stays in triage: choose a project first",
            ));
        }
        let from = loaded.category_of(&ticket.status_id);
        let mut is_forced = false;
        if target.category == Category::Ready && from != Category::Ready {
            let report = dor_for(tx, loaded, ticket)?;
            if !report.is_met {
                if force && ctx.is_human() {
                    is_forced = true;
                } else {
                    return Err(Error::DorNotMet(unmet_rules(&report)));
                }
            }
        }
        if target.category == Category::Cancelled && from != Category::Cancelled {
            let reason = reason
                .map(str::trim)
                .filter(|r| !r.is_empty())
                .ok_or_else(|| Error::invalid("reason", "cancelling a ticket needs a reason"))?;
            self.insert_comment(tx, ctx, ticket, reason)?;
        }
        self.enter_status(tx, ctx, loaded, ticket, target, is_forced)
    }

    fn insert_comment(&self, tx: &mut dyn Tx, ctx: &ActorCtx, ticket: &TicketRow, body: &str) -> Result<CommentRow> {
        let comment = CommentRow {
            id: new_id(),
            ticket_id: ticket.id.clone(),
            author_id: ctx.actor_id.clone(),
            body: clean_text("body", body, TEXT_MAX, true)?,
            created_at: self.now(),
            edited_at: None,
        };
        tx.upsert_comment(&comment)?;
        self.log(
            tx,
            ctx,
            Entity::ticket(ticket),
            "comment.added",
            json!({ "comment_id": comment.id }),
        )?;
        Ok(comment)
    }

    /// Quick capture: a title, maybe `#KEY`, into the triage status. Returns the new ticket.
    pub fn capture(&self, ctx: &ActorCtx, input: CaptureInput) -> Result<Ticket> {
        let (title, tagged) = split_capture_title(&input.title);
        let title = clean_text("title", &title, TITLE_MAX, true)?;
        let description = clean_text("note", input.note.as_deref().unwrap_or(""), TEXT_MAX, false)?;
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let mut project = match input.project.as_deref().or(tagged.as_deref()) {
                Some(key) => Some(find_project(tx, key)?),
                None => None,
            };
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
            if project.archived_at.is_some() {
                return Err(Error::Conflict(format!("the project {} is archived", project.key)));
            }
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
                        resolve_milestone(tx, &project.id, wanted)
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
            for (ticket, status) in created.iter_mut().zip(pending_status) {
                if let Some(status) = status {
                    self.change_status(tx, ctx, &loaded, ticket, &status, false, None)?;
                }
            }
            Ok(created.into_iter().map(|t| t.id).collect::<Vec<_>>())
        })?;
        ids.iter().map(|id| self.ticket_view(id)).collect()
    }

    pub fn update_ticket(&self, ctx: &ActorCtx, key: &str, patch: TicketPatch) -> Result<Ticket> {
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let mut ticket = find_ticket(tx, key)?;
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
                note(
                    &mut changes,
                    "type",
                    json!(
                        loaded
                            .types
                            .iter()
                            .find(|t| t.id == ticket.type_id)
                            .map(|t| t.name.clone())
                    ),
                    json!(kind.name),
                );
                ticket.type_id = kind.id.clone();
            }
            if let Some(priority) = patch.priority {
                note(&mut changes, "priority", json!(ticket.priority), json!(priority));
                ticket.priority = priority;
            }
            if let Some(target) = &patch.project {
                let mut target = find_project(tx, target)?;
                if ticket.project_id.as_deref() != Some(target.id.as_str()) {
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
                        Some(resolve_milestone(tx, &project_id, wanted)?)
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
                ticket.blocked_reason = reason
                    .as_deref()
                    .map(str::trim)
                    .filter(|r| !r.is_empty())
                    .map(|r| r.chars().take(500).collect());
            }
            let now = self.now();
            for handle in patch.add_assignees.iter().flatten() {
                let actor = loaded
                    .actor(handle)
                    .ok_or_else(|| Error::invalid("add_assignees", format!("unknown actor `{handle}`")))?;
                if !tx.assignees(&ticket.id)?.contains(&actor.id) {
                    tx.insert_assignee(&ticket.id, &actor.id, &ctx.actor_id, &now)?;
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
                    tx.delete_assignee(&ticket.id, &actor.id)?;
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
                let labels = tx.labels()?;
                if let Some(found) = labels
                    .iter()
                    .find(|l| l.id == *label || l.name.eq_ignore_ascii_case(label.trim()))
                {
                    tx.delete_ticket_label(&ticket.id, &found.id)?;
                    changes.insert(format!("label:{}", found.id), json!({ "removed": true }));
                }
            }
            if let Some(values) = &patch.custom_fields {
                for key in apply_fields(tx, &loaded, &ticket.id, &ticket.type_id, values, "")? {
                    changes.insert(format!("field:{key}"), json!({ "edited": true }));
                }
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

    /// Changes the status of a ticket. The DoR guards ready; only a human may force it, and it is traced.
    pub fn set_status(
        &self,
        ctx: &ActorCtx,
        key: &str,
        status: &str,
        force: bool,
        reason: Option<&str>,
    ) -> Result<Ticket> {
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let mut ticket = find_ticket(tx, key)?;
            let target = loaded.resolve_status(status)?.clone();
            self.change_status(tx, ctx, &loaded, &mut ticket, &target, force, reason)?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    /// Drag and drop: a new place in a column, maybe in another status.
    pub fn move_ticket(&self, ctx: &ActorCtx, input: MoveTicket) -> Result<Ticket> {
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let mut ticket = find_ticket(tx, &input.key)?;
            let previous_status = ticket.status_id.clone();
            if let Some(status) = input.status.as_deref() {
                let target = loaded.resolve_status(status)?.clone();
                self.change_status(
                    tx,
                    ctx,
                    &loaded,
                    &mut ticket,
                    &target,
                    input.force.unwrap_or(false),
                    None,
                )?;
            }
            let neighbour = |key: &Option<Option<String>>| -> Result<Option<String>> {
                match key {
                    Some(Some(key)) => Ok(Some(find_ticket(tx, key)?.position)),
                    _ => Ok(None),
                }
            };
            let lower = neighbour(&input.after)?;
            let upper = neighbour(&input.before)?;
            if input.after.is_some() || input.before.is_some() {
                ticket.position = position::between(lower.as_deref(), upper.as_deref());
                ticket.updated_at = self.now();
                tx.update_ticket(&ticket)?;
                // A move across columns is already told by its status change: one gesture, one entry.
                if ticket.status_id == previous_status {
                    self.log(tx, ctx, Entity::ticket(&ticket), "ticket.moved", json!({}))?;
                }
            }
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    /// Takes a ready, unblocked ticket for the caller, atomically: two callers never both win.
    pub fn claim_ticket(&self, ctx: &ActorCtx, key: &str) -> Result<Ticket> {
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let ticket = find_ticket(tx, key)?;
            let ticket_key = key_of(tx, &ticket)?;
            match loaded.category_of(&ticket.status_id) {
                Category::Ready => {}
                Category::InProgress => {
                    return Err(Error::AlreadyClaimed(format!("{ticket_key} is already in progress")));
                }
                other => {
                    return Err(Error::NotReady(format!(
                        "{ticket_key} is in the category {}, not ready",
                        other.as_str()
                    )));
                }
            }
            let open = open_dependencies(tx, &loaded, &ticket.id)?;
            if ticket.blocked_manual || !open.is_empty() {
                let why = if open.is_empty() {
                    ticket
                        .blocked_reason
                        .clone()
                        .unwrap_or_else(|| "blocked by hand".into())
                } else {
                    format!("waits for {}", open.join(", "))
                };
                return Err(Error::Blocked(format!("{ticket_key} is blocked: {why}")));
            }
            let target = loaded.default_status(Category::InProgress)?.clone();
            let now = self.now();
            if !tx.claim(&ticket.id, &target.id, &now)? {
                return Err(Error::AlreadyClaimed(format!(
                    "{ticket_key} was just claimed by someone else"
                )));
            }
            if !tx.assignees(&ticket.id)?.contains(&ctx.actor_id) {
                tx.insert_assignee(&ticket.id, &ctx.actor_id, &ctx.actor_id, &now)?;
            }
            self.log(
                tx,
                ctx,
                Entity::ticket(&ticket),
                "ticket.claimed",
                json!({ "to": target.name }),
            )?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

    /// Hands a ticket back: the default ready status, and the caller leaves its assignees.
    pub fn release_ticket(&self, ctx: &ActorCtx, key: &str, reason: Option<&str>) -> Result<Ticket> {
        let id = self.write(|tx| {
            let loaded = Loaded::load(tx)?;
            let mut ticket = find_ticket(tx, key)?;
            if loaded.category_of(&ticket.status_id) != Category::InProgress {
                return Err(Error::Conflict(format!("{} is not in progress", key_of(tx, &ticket)?)));
            }
            let target = loaded.default_status(Category::Ready)?.clone();
            if let Some(reason) = reason.map(str::trim).filter(|r| !r.is_empty()) {
                self.insert_comment(tx, ctx, &ticket, reason)?;
            }
            tx.delete_assignee(&ticket.id, &ctx.actor_id)?;
            self.enter_status(tx, ctx, &loaded, &mut ticket, &target, false)?;
            self.log(
                tx,
                ctx,
                Entity::ticket(&ticket),
                "ticket.released",
                json!({ "reason": reason }),
            )?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
    }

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

    pub fn add_checklist_item(&self, ctx: &ActorCtx, key: &str, kind: ChecklistKind, text: &str) -> Result<Ticket> {
        let text = clean_text("text", text, 1000, true)?;
        let id = self.write(|tx| {
            let ticket = find_ticket(tx, key)?;
            let items = tx.checklist(&ticket.id)?;
            let item = ChecklistItem {
                id: new_id(),
                kind,
                text: text.clone(),
                checked: false,
                position: position::after(items.iter().map(|i| i.position.as_str()).max()),
            };
            tx.upsert_checklist_item(&ticket.id, &item)?;
            self.log(
                tx,
                ctx,
                Entity::ticket(&ticket),
                "checklist.added",
                json!({ "kind": kind, "text": item.text }),
            )?;
            Ok(ticket.id)
        })?;
        self.ticket_view(&id)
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
                item.text = clean_text("text", text, 1000, true)?;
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
            let mut ticket = find_ticket_any(tx, key)?;
            ticket.deleted_at = None;
            tx.update_ticket(&ticket)?;
            self.log(tx, ctx, Entity::ticket(&ticket), "ticket.restored", json!({}))?;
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
