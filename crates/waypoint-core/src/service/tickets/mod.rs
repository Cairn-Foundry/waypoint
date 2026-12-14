// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Tickets: creation, edits, the workflow (DoR, claim, release), checklists, links, dependencies, comments.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};
use waypoint_api::{Category, ChecklistKind, DorReport, FieldType, Status};

use super::config::INBOX_SEQ_KEY;
use super::projects::project_has_repositories;
use super::{Entity, clean_text, find_project};
use crate::rules::{self, DorInput, TEXT_MAX, evaluate_dor, field_applies, ticket_key, unmet_rules};
use crate::store::{CommentRow, ProjectRow, TicketRow, Tx};
use crate::{ActorCtx, Error, Loaded, Result, Workspace, new_id};

mod checklist;
mod comments;
mod create;
mod relations;
mod trash;
mod update;
mod workflow;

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
/// They hold back its completion.
pub(crate) fn open_dependencies(tx: &dyn Tx, loaded: &Loaded, ticket_id: &str) -> Result<Vec<String>> {
    dependencies_matching(tx, loaded, ticket_id, |_| Ok(true))
}

/// The open dependencies that hold back the start of a ticket. One in progress with a merge request
/// no longer does: the work stacks on its branch, as stacked merge requests do. It still holds back
/// the completion of the ticket until it is closed.
pub(crate) fn dependencies_holding_start(tx: &dyn Tx, loaded: &Loaded, ticket_id: &str) -> Result<Vec<String>> {
    dependencies_matching(tx, loaded, ticket_id, |dependency| {
        Ok(!rules::is_stacked_dependency(
            loaded.category_of(&dependency.status_id),
            &tx.links(&dependency.id)?,
        ))
    })
}

fn dependencies_matching(
    tx: &dyn Tx,
    loaded: &Loaded,
    ticket_id: &str,
    mut is_kept: impl FnMut(&TicketRow) -> Result<bool>,
) -> Result<Vec<String>> {
    let mut open = Vec::new();
    for id in tx.dependencies(ticket_id)? {
        if let Some(dependency) = tx.ticket(&id)?
            && dependency.deleted_at.is_none()
            && !loaded.category_of(&dependency.status_id).is_closed()
            && is_kept(&dependency)?
        {
            open.push(key_of(tx, &dependency)?);
        }
    }
    Ok(open)
}

/// Why a ticket may not start yet: a dependency that holds it back or a block by hand; `None` when it may.
pub(crate) fn why_blocked(tx: &dyn Tx, loaded: &Loaded, ticket: &TicketRow) -> Result<Option<String>> {
    let open = dependencies_holding_start(tx, loaded, &ticket.id)?;
    Ok(if !open.is_empty() {
        Some(format!("waits for {}", open.join(", ")))
    } else if ticket.blocked_manual {
        Some(
            ticket
                .blocked_reason
                .clone()
                .unwrap_or_else(|| "blocked by hand".into()),
        )
    } else {
        None
    })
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

/// Resolves a label by id or name for a ticket of `project_id`. A new name creates a project label, but
/// only for an administrator: labels are configuration every member shares, so a member or an agent
/// names the existing ones.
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
        Some(project_id) if ctx.is_human() && ctx.is_admin => {
            Ok(ws.insert_label(tx, ctx, Some(project_id.to_owned()), wanted, None)?.id)
        }
        Some(_) => Err(Error::invalid(
            "labels",
            format!("unknown label `{wanted}`: only an administrator creates a label"),
        )),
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
        // A position only orders a column: the ticket enters its new one at the end, never on a sibling's key.
        ticket.position =
            rules::position::after(tx.last_position(ticket.project_id.as_deref(), &target.id)?.as_deref());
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
        // A status change never skips what a claim would check: the work starts unblocked, from a ticket that
        // met the Definition of Ready, and nothing is done that was never ready
        // (a cancelled ticket may have left draft without ever meeting it).
        let enters = |category: Category| target.category == category && from != category;
        if enters(Category::InProgress)
            && let Some(why) = why_blocked(tx, loaded, ticket)?
        {
            return Err(Error::Blocked(format!("{} is blocked: {why}", key_of(tx, ticket)?)));
        }
        // Work stacked on a dependency still in progress is not done before it: a person may force it.
        if enters(Category::Done) && !(force && ctx.is_human()) {
            let open = open_dependencies(tx, loaded, &ticket.id)?;
            if !open.is_empty() {
                return Err(Error::Blocked(format!(
                    "{} waits for {} to be done first",
                    key_of(tx, ticket)?,
                    open.join(", ")
                )));
            }
        }
        let needs_dor = enters(Category::Ready)
            || (enters(Category::InProgress) && from != Category::Ready)
            || (enters(Category::Done) && !matches!(from, Category::Ready | Category::InProgress));
        if needs_dor {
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
}
