// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The tools of the server: their input types, their descriptions, and the call of each into the core.

use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use waypoint_api::{
    CaptureInput, Category, ChecklistKind, Configuration, LinkKind, NewRepository, NewTicket, Priority, TicketFilter,
    TicketPatch,
};
use waypoint_core::{ActorCtx, Error, Result, Workspace};

use crate::readable::{CreatedTicket, MilestoneView, Names, OverviewView, ProjectView, TicketLine, TicketView};

const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoParams {}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListProjectsParams {
    /// Include archived projects. Default false.
    #[serde(default)]
    pub include_archived: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectKeyParams {
    /// Project key, for example `DEMO`.
    pub key: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListTicketsParams {
    /// Project key.
    pub project: Option<String>,
    /// Status category: triage, draft, ready, in_progress, done or cancelled.
    pub category: Option<Category>,
    /// Status name, for example `In review`.
    pub status: Option<String>,
    /// Milestone name (with `project`) or id.
    pub milestone: Option<String>,
    /// Label name.
    pub label: Option<String>,
    /// Handle of an assigned actor.
    pub assignee: Option<String>,
    /// Repository name.
    pub repository: Option<String>,
    /// Ticket type name, for example `Bug`.
    pub r#type: Option<String>,
    pub priority: Option<Priority>,
    /// Only blocked (true) or only unblocked (false) tickets.
    pub blocked: Option<bool>,
    /// Full-text search in titles and descriptions.
    pub query: Option<String>,
    /// Page size, 50 by default, 200 at most.
    pub limit: Option<u32>,
    /// The `next_cursor` of the previous page.
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TicketKeyParams {
    /// Ticket key, for example `DEMO-12`.
    pub key: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProjectParams {
    /// 2 to 6 capital letters, used in ticket keys.
    pub key: String,
    pub name: String,
    /// Markdown.
    pub description: Option<String>,
    pub repositories: Option<Vec<NewRepository>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateMilestoneParams {
    /// Project key.
    pub project: String,
    pub name: String,
    /// What the milestone delivers, in markdown.
    pub goal: String,
    /// YYYY-MM-DD.
    pub start_date: Option<String>,
    /// YYYY-MM-DD.
    pub target_date: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTicketsParams {
    /// Project key.
    pub project: String,
    /// Created in one transaction: all or none. `depends_on` takes existing keys or `#n`, the n-th ticket of this list.
    pub tickets: Vec<NewTicket>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateTicketParams {
    /// Ticket key.
    pub key: String,
    /// Acceptance criteria to append.
    pub add_acceptance_criteria: Option<Vec<String>>,
    /// Subtasks to append.
    pub add_subtasks: Option<Vec<String>>,
    /// Only the fields given change.
    #[serde(flatten)]
    pub patch: TicketPatch,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetStatusParams {
    /// Ticket key.
    pub key: String,
    /// Status name (see get_configuration) or a category name, which means its default status.
    pub status: String,
    /// Required to cancel a ticket; recorded as a comment.
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReleaseParams {
    /// Ticket key.
    pub key: String,
    /// Why the ticket is handed back; recorded as a comment.
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddCommentParams {
    /// Ticket key.
    pub key: String,
    /// Markdown.
    pub body: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetChecklistItemParams {
    /// Ticket key.
    pub key: String,
    /// The `id` of an acceptance criterion or subtask, from get_ticket.
    pub item_id: String,
    pub checked: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddLinkParams {
    /// Ticket key.
    pub key: String,
    /// An http or https URL.
    pub url: String,
    /// merge_request (also for a pull request), document or other.
    pub kind: LinkKind,
    pub title: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ProjectList {
    pub projects: Vec<ProjectView>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ProjectDetailView {
    pub project: ProjectView,
    pub milestones: Vec<MilestoneView>,
    /// Labels a ticket of this project may carry.
    pub labels: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TicketPage {
    pub tickets: Vec<TicketLine>,
    pub next_cursor: Option<String>,
    pub total: u32,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CreatedTickets {
    pub tickets: Vec<CreatedTicket>,
}

/// One tool as `tools/list` shows it and as the contract files record it.
pub struct ToolDef {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub is_read_only: bool,
    pub input: fn() -> Value,
    pub output: fn() -> Value,
}

/// A JSON schema with every subschema inlined, as MCP clients read them most reliably.
pub fn schema<T: JsonSchema>() -> Value {
    let mut value = SchemaSettings::draft2020_12()
        .with(|settings| settings.inline_subschemas = true)
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value();
    if let Some(object) = value.as_object_mut() {
        object.remove("$schema");
        object.remove("title");
    }
    value
}

macro_rules! tool {
    ($name:literal, $title:literal, $read:expr, $input:ty, $output:ty, $description:expr) => {
        ToolDef {
            name: $name,
            title: $title,
            description: $description,
            is_read_only: $read,
            input: schema::<$input>,
            output: schema::<$output>,
        }
    };
}

pub fn tools() -> Vec<ToolDef> {
    vec![
        tool!(
            "get_overview",
            "Overview",
            true,
            NoParams,
            OverviewView,
            "Where every project stands: counts per status category, active milestone, the ready and unblocked tickets of all projects (most urgent first), the tickets in progress, and what needs attention (stagnant work, blocked tickets, late milestones). Start here to find work."
        ),
        tool!(
            "get_configuration",
            "Configuration",
            true,
            NoParams,
            Configuration,
            "The global configuration every project shares: statuses and their fixed categories (triage, draft, ready, in_progress, done, cancelled), ticket types with their description templates, custom fields (key, type, options, which are required by the Definition of Ready), labels, and the active Definition of Ready rules. Read it before creating or moving tickets."
        ),
        tool!(
            "list_projects",
            "List projects",
            true,
            ListProjectsParams,
            ProjectList,
            "Projects with their repositories and ticket counts per category."
        ),
        tool!(
            "get_project",
            "Get project",
            true,
            ProjectKeyParams,
            ProjectDetailView,
            "One project by key: description, repositories, milestones with goals, dates and progress, and the labels its tickets may carry."
        ),
        tool!(
            "list_tickets",
            "List tickets",
            true,
            ListTicketsParams,
            TicketPage,
            "Ticket summaries matching every filter given, in board order, paginated (pass next_cursor back for the next page). Use category=ready and blocked=false to find work that can be taken now."
        ),
        tool!(
            "get_ticket",
            "Get ticket",
            true,
            TicketKeyParams,
            TicketView,
            "Everything about one ticket by key: description, acceptance criteria and subtasks (with the ids set_checklist_item needs), Definition of Ready rule by rule, dependencies, links, custom fields, recent comments, and the target repository with its remote URL and local path."
        ),
        tool!(
            "capture",
            "Capture an idea",
            false,
            CaptureInput,
            TicketView,
            "Drops an idea in the Inbox (triage). Give a project key, or write #KEY in the title, to attach it to a project; it still waits in triage until someone refines it."
        ),
        tool!(
            "create_project",
            "Create project",
            false,
            CreateProjectParams,
            ProjectView,
            "Creates a project. The key (2 to 6 capital letters) prefixes its ticket keys. Repositories are optional; when a project has some, a ticket needs a target repository to be ready."
        ),
        tool!(
            "create_milestone",
            "Create milestone",
            false,
            CreateMilestoneParams,
            MilestoneView,
            "Creates a milestone (a deliverable increment with a goal and optional dates) in a project."
        ),
        tool!(
            "create_tickets",
            "Create tickets",
            false,
            CreateTicketsParams,
            CreatedTickets,
            "Creates several tickets in one transaction, in the draft status unless a status is given. Each ticket takes title, description (the type template when absent), type, priority, milestone and repository by name, acceptance_criteria and subtasks as lists of text, labels by name (unknown names become project labels), custom_fields by key, and depends_on with existing keys or #n references to the n-th ticket of the same call, so a whole project is broken down in one call. Answers with each key and the Definition of Ready rules still missing."
        ),
        tool!(
            "update_ticket",
            "Update ticket",
            false,
            UpdateTicketParams,
            TicketView,
            "Changes only the fields given: title, description, add_acceptance_criteria and add_subtasks (texts to append), type, priority, project (moves the ticket; it gets a new key and keeps the old one as an alias), milestone and repository (null clears), blocked_manual and blocked_reason, add_assignees and remove_assignees (handles), add_labels and remove_labels (names), custom_fields by key (null clears a value). Assigning never reserves a ticket: use claim_ticket to take it."
        ),
        tool!(
            "set_status",
            "Set status",
            false,
            SetStatusParams,
            TicketView,
            "Moves a ticket to a status, by status name or category name. Entering a ready status checks the Definition of Ready and fails with dor_not_met and the missing rules; it cannot be forced here. A ticket without project stays in triage. Cancelling requires a reason."
        ),
        tool!(
            "claim_ticket",
            "Claim ticket",
            false,
            TicketKeyParams,
            TicketView,
            "Takes a ready, unblocked ticket atomically: it moves to the default in-progress status and the caller joins its assignees. Fails with not_ready, blocked (with the dependencies it waits for) or already_claimed when someone else took it first. Two callers never both win."
        ),
        tool!(
            "release_ticket",
            "Release ticket",
            false,
            ReleaseParams,
            TicketView,
            "Hands an in-progress ticket back: it returns to the default ready status and the caller leaves its assignees. Give a reason so the next taker knows why."
        ),
        tool!(
            "add_comment",
            "Add comment",
            false,
            AddCommentParams,
            TicketView,
            "Adds a markdown comment to a ticket: progress, questions, decisions, a summary of the work done."
        ),
        tool!(
            "set_checklist_item",
            "Check an item",
            false,
            SetChecklistItemParams,
            TicketView,
            "Checks or unchecks an acceptance criterion or a subtask, by the item id get_ticket returns."
        ),
        tool!(
            "add_link",
            "Add link",
            false,
            AddLinkParams,
            TicketView,
            "Attaches a link to a ticket: a merge or pull request, a document, anything else (http or https only)."
        ),
    ]
}

fn params<T: DeserializeOwned>(arguments: Value) -> Result<T> {
    let arguments = if arguments.is_null() { json!({}) } else { arguments };
    serde_json::from_value(arguments).map_err(|error| Error::invalid("arguments", error.to_string()))
}

fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// Runs one tool. Returns the structured answer and a one-line summary for the model.
pub fn call(ws: &Workspace, ctx: &ActorCtx, name: &str, arguments: Value) -> Result<(Value, String)> {
    let names = || Names::load(ws);
    let ticket = |t: waypoint_api::Ticket, verb: &str| -> Result<(Value, String)> {
        let summary = format!("{} {verb}: {} [{}]", t.key, t.title, t.category.as_str());
        Ok((to_value(&names()?.ticket(t)), summary))
    };
    match name {
        "get_overview" => {
            params::<NoParams>(arguments)?;
            let view = names()?.overview(ws.overview()?);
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
        "get_configuration" => {
            params::<NoParams>(arguments)?;
            let config = ws.configuration()?;
            let summary = format!(
                "{} statuses, {} types, {} custom fields",
                config.statuses.iter().filter(|s| s.archived_at.is_none()).count(),
                config.types.iter().filter(|t| t.archived_at.is_none()).count(),
                config.custom_fields.iter().filter(|f| f.archived_at.is_none()).count()
            );
            Ok((to_value(&config), summary))
        }
        "list_projects" => {
            let p: ListProjectsParams = params(arguments)?;
            let names = names()?;
            let projects: Vec<ProjectView> = ws
                .list_projects(p.include_archived)?
                .into_iter()
                .map(|p| names.project(p))
                .collect();
            let summary = format!("{} projects", projects.len());
            Ok((to_value(&ProjectList { projects }), summary))
        }
        "get_project" => {
            let p: ProjectKeyParams = params(arguments)?;
            let names = names()?;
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
        "list_tickets" => {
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
            let names = names()?;
            let view = TicketPage {
                tickets: page.items.iter().map(|t| names.line(t)).collect(),
                next_cursor: page.next_cursor,
                total: page.total,
            };
            let summary = format!("{} of {} tickets", view.tickets.len(), view.total);
            Ok((to_value(&view), summary))
        }
        "get_ticket" => ticket(ws.get_ticket(&params::<TicketKeyParams>(arguments)?.key)?, "read"),
        "capture" => ticket(ws.capture(ctx, params::<CaptureInput>(arguments)?)?, "captured"),
        "create_project" => {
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
            Ok((to_value(&names()?.project(project)), summary))
        }
        "create_milestone" => {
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
            Ok((to_value(&names()?.milestone_view(milestone)), summary))
        }
        "create_tickets" => {
            let p: CreateTicketsParams = params(arguments)?;
            let created = ws.create_tickets(ctx, &p.project, p.tickets)?;
            let names = names()?;
            let tickets: Vec<CreatedTicket> = created.iter().map(|t| names.created(t)).collect();
            let keys: Vec<&str> = tickets.iter().map(|t| t.key.as_str()).collect();
            let summary = format!("{} tickets created: {}", tickets.len(), keys.join(", "));
            Ok((to_value(&CreatedTickets { tickets }), summary))
        }
        "update_ticket" => {
            let p: UpdateTicketParams = params(arguments)?;
            let mut updated = ws.update_ticket(ctx, &p.key, p.patch)?;
            let items = [
                (ChecklistKind::Criterion, p.add_acceptance_criteria),
                (ChecklistKind::Subtask, p.add_subtasks),
            ];
            for (kind, texts) in items {
                for text in texts.into_iter().flatten() {
                    updated = ws.add_checklist_item(ctx, &updated.key, kind, &text)?;
                }
            }
            ticket(updated, "updated")
        }
        "set_status" => {
            let p: SetStatusParams = params(arguments)?;
            ticket(
                ws.set_status(ctx, &p.key, &p.status, false, p.reason.as_deref())?,
                "moved",
            )
        }
        "claim_ticket" => ticket(
            ws.claim_ticket(ctx, &params::<TicketKeyParams>(arguments)?.key)?,
            "claimed",
        ),
        "release_ticket" => {
            let p: ReleaseParams = params(arguments)?;
            ticket(ws.release_ticket(ctx, &p.key, p.reason.as_deref())?, "released")
        }
        "add_comment" => {
            let p: AddCommentParams = params(arguments)?;
            ticket(ws.add_comment(ctx, &p.key, &p.body)?, "commented")
        }
        "set_checklist_item" => {
            let p: SetChecklistItemParams = params(arguments)?;
            ticket(
                ws.update_checklist_item(ctx, &p.key, &p.item_id, None, Some(p.checked), None)?,
                "checklist updated",
            )
        }
        "add_link" => {
            let p: AddLinkParams = params(arguments)?;
            ticket(
                ws.add_link(ctx, &p.key, &p.url, p.kind, p.title.as_deref())?,
                "link added",
            )
        }
        other => Err(Error::not_found(format!("tool `{other}`"))),
    }
}
