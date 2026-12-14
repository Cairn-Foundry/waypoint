// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The handler of each tool: its arguments into a core call, the answer into a readable view.

use serde_json::Value;
use waypoint_api::{CaptureInput, LinkKind, TicketFilter};
use waypoint_core::{ActorCtx, Result, Workspace};

use super::{
    AddCommentParams, AddLinkParams, CreateMilestoneParams, CreateProjectParams, CreateTicketsParams, CreatedTickets,
    DEFAULT_LIMIT, ListProjectsParams, ListTicketsParams, MAX_LIMIT, NoParams, ProjectDetailView, ProjectKeyParams,
    ProjectList, ReleaseParams, SetChecklistItemParams, SetStatusParams, TicketKeyParams, TicketPage,
    UpdateTicketParams, params, to_value,
};
use crate::readable::{CreatedTicket, Names, ProjectView};

type Answer = (Value, String);

/// A ticket as the model reads it, with the summary line every ticket tool answers.
fn ticket(ws: &Workspace, t: waypoint_api::Ticket, verb: &str) -> Result<Answer> {
    let trash = if t.deleted_at.is_some() { " (in the trash)" } else { "" };
    let summary = format!("{} {verb}{trash}: {} [{}]", t.key, t.title, t.category.as_str());
    Ok((to_value(&Names::load(ws)?.ticket(t)), summary))
}

pub(super) fn get_overview(ws: &Workspace, _ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    params::<NoParams>(arguments)?;
    let view = Names::load(ws)?.overview(ws.overview()?);
    let summary = format!(
        "{} projects, {} ready, {} in progress, {} to watch, {} in the Inbox",
        view.projects.len(),
        view.ready.len(),
        view.in_progress.len(),
        view.watch.len(),
        view.inbox_count
    );
    Ok((to_value(&view), summary))
}

pub(super) fn get_configuration(ws: &Workspace, _ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    params::<NoParams>(arguments)?;
    let config = Names::load(ws)?.configuration();
    let summary = format!(
        "{} statuses, {} types, {} custom fields",
        config.statuses.iter().filter(|s| s.archived_at.is_none()).count(),
        config.types.iter().filter(|t| t.archived_at.is_none()).count(),
        config.custom_fields.iter().filter(|f| f.archived_at.is_none()).count()
    );
    Ok((to_value(&config), summary))
}

pub(super) fn list_projects(ws: &Workspace, _ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    let p: ListProjectsParams = params(arguments)?;
    let names = Names::load(ws)?;
    let projects: Vec<ProjectView> = ws
        .list_projects(p.include_archived)?
        .into_iter()
        .map(|p| names.project(p))
        .collect();
    let summary = format!("{} projects", projects.len());
    Ok((to_value(&ProjectList { projects }), summary))
}

pub(super) fn get_project(ws: &Workspace, _ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    let p: ProjectKeyParams = params(arguments)?;
    let names = Names::load(ws)?;
    let detail = ws.get_project(&p.key)?;
    let view = ProjectDetailView {
        project: names.project(detail.project),
        milestones: detail
            .milestones
            .into_iter()
            .filter(|m| m.archived_at.is_none())
            .map(|m| names.milestone_view(m))
            .collect(),
        labels: detail.labels.into_iter().map(|l| l.name).collect(),
    };
    let summary = format!(
        "{} - {}, {} milestones",
        view.project.key,
        view.project.name,
        view.milestones.len()
    );
    Ok((to_value(&view), summary))
}

pub(super) fn list_tickets(ws: &Workspace, _ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    let p: ListTicketsParams = params(arguments)?;
    let filter = TicketFilter {
        project: p.project,
        category: p.category.map(|c| vec![c]),
        status: p.status,
        milestone: p.milestone,
        label: p.label,
        assignee: p.assignee,
        repository: p.repository,
        r#type: p.r#type,
        priority: p.priority,
        blocked: p.blocked,
        query: p.query,
        limit: Some(p.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)),
        cursor: p.cursor,
        ..TicketFilter::default()
    };
    let page = ws.list_tickets(&filter)?;
    let names = Names::load(ws)?;
    let view = TicketPage {
        tickets: page.items.iter().map(|t| names.line(t)).collect(),
        next_cursor: page.next_cursor,
        total: page.total,
    };
    let summary = format!("{} of {} tickets", view.tickets.len(), view.total);
    Ok((to_value(&view), summary))
}

pub(super) fn get_ticket(ws: &Workspace, _ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    ticket(ws, ws.get_ticket(&params::<TicketKeyParams>(arguments)?.key)?, "read")
}

pub(super) fn capture(ws: &Workspace, ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    ticket(ws, ws.capture(ctx, params::<CaptureInput>(arguments)?)?, "captured")
}

pub(super) fn create_project(ws: &Workspace, ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    let p: CreateProjectParams = params(arguments)?;
    let project = ws.create_project(
        ctx,
        waypoint_api::NewProject {
            key: p.key,
            name: p.name,
            description: p.description,
            color: None,
            icon: None,
            repositories: p.repositories,
        },
    )?;
    let summary = format!("project {} created", project.key);
    Ok((to_value(&Names::load(ws)?.project(project)), summary))
}

pub(super) fn create_milestone(ws: &Workspace, ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    let p: CreateMilestoneParams = params(arguments)?;
    let milestone = ws.create_milestone(
        ctx,
        waypoint_api::NewMilestone {
            project: p.project,
            name: p.name,
            goal: Some(p.goal),
            start_date: p.start_date,
            target_date: p.target_date,
        },
    )?;
    let summary = format!("milestone {} created in {}", milestone.name, milestone.project_key);
    Ok((to_value(&Names::load(ws)?.milestone_view(milestone)), summary))
}

pub(super) fn create_tickets(ws: &Workspace, ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    let p: CreateTicketsParams = params(arguments)?;
    let created = ws.create_tickets(ctx, &p.project, p.tickets)?;
    let names = Names::load(ws)?;
    let tickets: Vec<CreatedTicket> = created.iter().map(|t| names.created(t)).collect();
    let keys: Vec<&str> = tickets.iter().map(|t| t.key.as_str()).collect();
    let summary = format!("{} tickets created: {}", tickets.len(), keys.join(", "));
    Ok((to_value(&CreatedTickets { tickets }), summary))
}

pub(super) fn update_ticket(ws: &Workspace, ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    let p: UpdateTicketParams = params(arguments)?;
    ticket(ws, ws.update_ticket(ctx, &p.key, p.patch)?, "updated")
}

pub(super) fn set_status(ws: &Workspace, ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    let p: SetStatusParams = params(arguments)?;
    ticket(
        ws,
        ws.set_status(ctx, &p.key, &p.status, false, p.reason.as_deref())?,
        "moved",
    )
}

pub(super) fn claim_ticket(ws: &Workspace, ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    ticket(
        ws,
        ws.claim_ticket(ctx, &params::<TicketKeyParams>(arguments)?.key)?,
        "claimed",
    )
}

pub(super) fn release_ticket(ws: &Workspace, ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    let p: ReleaseParams = params(arguments)?;
    ticket(ws, ws.release_ticket(ctx, &p.key, p.reason.as_deref())?, "released")
}

pub(super) fn add_comment(ws: &Workspace, ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    let p: AddCommentParams = params(arguments)?;
    ticket(ws, ws.add_comment(ctx, &p.key, &p.body)?, "commented")
}

pub(super) fn set_checklist_item(ws: &Workspace, ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    let p: SetChecklistItemParams = params(arguments)?;
    ticket(
        ws,
        ws.update_checklist_item(ctx, &p.key, &p.item_id, None, Some(p.checked), None)?,
        "checklist updated",
    )
}

pub(super) fn add_link(ws: &Workspace, ctx: &ActorCtx, arguments: Value) -> Result<Answer> {
    let p: AddLinkParams = params(arguments)?;
    let kind = p.kind.unwrap_or_else(|| link_kind_of(&p.url));
    ticket(
        ws,
        ws.add_link(ctx, &p.key, &p.url, kind, p.title.as_deref())?,
        "link added",
    )
}

/// The kind of a link given without one, read from its URL: the path of a GitLab merge request or a
/// GitHub, Gitea or Bitbucket pull request names a merge request; any other link is other.
pub(crate) fn link_kind_of(url: &str) -> LinkKind {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let is_merge_request =
        path.split('/').collect::<Vec<_>>().windows(2).any(|pair| {
            matches!(pair[0], "merge_requests" | "pull" | "pulls" | "pull-requests") && !pair[1].is_empty()
        });
    if is_merge_request {
        LinkKind::MergeRequest
    } else {
        LinkKind::Other
    }
}
