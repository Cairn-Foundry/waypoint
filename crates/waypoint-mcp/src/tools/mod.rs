// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The tools of the server: their input types, their descriptions, and the call of each into the core.

use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use waypoint_api::{CaptureInput, Category, LinkKind, NewRepository, NewTicket, Priority, TicketPatch};
use waypoint_core::{ActorCtx, Error, Result, Workspace};

use crate::readable::{
    ConfigurationView, CreatedTicket, MilestoneView, OverviewView, ProjectView, TicketLine, TicketView,
};

mod run;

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
    /// merge_request (also for a pull request), document or other. Left out, it is read from the URL:
    /// a merge or pull request URL is a merge_request, any other one is other.
    pub kind: Option<LinkKind>,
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

/// What a tool does to the workspace, which its annotations tell the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Read,
    /// Adds something new and changes nothing that exists.
    Additive,
    /// Changes or overwrites what exists: a status, a field, an assignment, a checked item.
    Destructive,
}

/// One tool as `tools/list` shows it and as the contract files record it.
pub struct ToolDef {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub effect: Effect,
    pub input: fn() -> Value,
    pub output: fn() -> Value,
    /// Parses the arguments, calls the core, and returns the answer with a one-line summary.
    pub run: fn(&Workspace, &ActorCtx, Value) -> Result<(Value, String)>,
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
    ($name:ident, $title:literal, $effect:ident, $input:ty, $output:ty, $description:expr) => {
        ToolDef {
            name: stringify!($name),
            title: $title,
            description: $description,
            effect: Effect::$effect,
            input: input_schema::<$input>,
            output: schema::<$output>,
            run: run::$name,
        }
    };
}

pub fn tools() -> Vec<ToolDef> {
    vec![
        tool!(
            get_overview,
            "Overview",
            Read,
            NoParams,
            OverviewView,
            "Where every project stands: counts per status category, active milestone, the ready and unblocked tickets of all projects (most urgent first), the tickets in progress, and what needs attention (stagnant work, blocked tickets, late milestones). Start here to find work."
        ),
        tool!(
            get_configuration,
            "Configuration",
            Read,
            NoParams,
            ConfigurationView,
            "The global configuration every project shares: statuses and their fixed categories (triage, draft, ready, in_progress, done, cancelled), ticket types with their description templates, custom fields (key, type, options, which are required by the Definition of Ready), labels, and the active Definition of Ready rules. Read it before creating or moving tickets."
        ),
        tool!(
            list_projects,
            "List projects",
            Read,
            ListProjectsParams,
            ProjectList,
            "Projects with their repositories and ticket counts per category."
        ),
        tool!(
            get_project,
            "Get project",
            Read,
            ProjectKeyParams,
            ProjectDetailView,
            "One project by key: description, repositories, milestones with goals, dates and progress, and the labels its tickets may carry."
        ),
        tool!(
            list_tickets,
            "List tickets",
            Read,
            ListTicketsParams,
            TicketPage,
            "Ticket summaries matching every filter given, in board order, paginated (pass next_cursor back for the next page). Use category=ready and blocked=false to find work that can be taken now."
        ),
        tool!(
            get_ticket,
            "Get ticket",
            Read,
            TicketKeyParams,
            TicketView,
            "Everything about one ticket by key: description, acceptance criteria and subtasks (with the ids set_checklist_item needs), Definition of Ready rule by rule, dependencies, links, custom fields, recent comments, and the target repository with its remote URL and local path."
        ),
        tool!(
            capture,
            "Capture an idea",
            Additive,
            CaptureInput,
            TicketView,
            "Drops an idea in the Inbox (triage). Give a project key, or write #KEY in the title, to attach it to a project; it still waits in triage until someone refines it."
        ),
        tool!(
            create_project,
            "Create project",
            Additive,
            CreateProjectParams,
            ProjectView,
            "Creates a project. The key (2 to 6 capital letters) prefixes its ticket keys. Repositories are optional; when a project has some, a ticket needs a target repository to be ready."
        ),
        tool!(
            create_milestone,
            "Create milestone",
            Additive,
            CreateMilestoneParams,
            MilestoneView,
            "Creates a milestone (a deliverable increment with a goal and optional dates) in a project."
        ),
        tool!(
            create_tickets,
            "Create tickets",
            Additive,
            CreateTicketsParams,
            CreatedTickets,
            "Creates several tickets in one transaction, in the draft status unless a status is given. Each ticket takes title, description (the type template when absent), type, priority, milestone and repository by name, acceptance_criteria and subtasks as lists of text, labels by name (existing ones only: an unknown name fails with validation_failed, since only a person who administers creates labels), custom_fields by key, and depends_on with existing keys or #n references to the n-th ticket of the same call, so a whole project is broken down in one call. Answers with each key and the Definition of Ready rules still missing."
        ),
        tool!(
            update_ticket,
            "Update ticket",
            Destructive,
            UpdateTicketParams,
            TicketView,
            "Changes only the fields given: title, description, add_acceptance_criteria and add_subtasks (texts to append), type, priority, project (moves the ticket; it gets a new key and keeps the old one as an alias), milestone and repository (null clears), blocked_manual and blocked_reason, add_assignees and remove_assignees (handles; an agent may take only itself off a ticket), add_labels and remove_labels (names of existing labels), custom_fields by key (null clears a value). Assigning never reserves a ticket: use claim_ticket to take it."
        ),
        tool!(
            set_status,
            "Set status",
            Destructive,
            SetStatusParams,
            TicketView,
            "Moves a ticket to a status, by status name or category name. Entering a ready status checks the Definition of Ready and fails with dor_not_met and the missing rules; it cannot be forced here. Starting work (in_progress) holds the checks of claim_ticket: it fails with blocked while the ticket is blocked, and with dor_not_met unless the ticket comes from ready. Entering done from anything but ready or in_progress also needs the Definition of Ready. A ticket without project stays in triage. Cancelling requires a reason."
        ),
        tool!(
            claim_ticket,
            "Claim ticket",
            Destructive,
            TicketKeyParams,
            TicketView,
            "Takes a ready, unblocked ticket atomically: it moves to the default in-progress status and the caller joins its assignees. Fails with not_ready, blocked (with the dependencies it waits for) or already_claimed when someone else took it first. Two callers never both win."
        ),
        tool!(
            release_ticket,
            "Release ticket",
            Destructive,
            ReleaseParams,
            TicketView,
            "Hands an in-progress ticket back: it returns to the default ready status and the caller leaves its assignees. Only an assignee may release it: it fails with forbidden otherwise. Give a reason so the next taker knows why."
        ),
        tool!(
            add_comment,
            "Add comment",
            Additive,
            AddCommentParams,
            TicketView,
            "Adds a markdown comment to a ticket: progress, questions, decisions, a summary of the work done."
        ),
        tool!(
            set_checklist_item,
            "Check an item",
            Destructive,
            SetChecklistItemParams,
            TicketView,
            "Checks or unchecks an acceptance criterion or a subtask, by the item id get_ticket returns."
        ),
        tool!(
            add_link,
            "Add link",
            Additive,
            AddLinkParams,
            TicketView,
            "Attaches a link to a ticket: a merge or pull request, a document, anything else (http or https only)."
        ),
    ]
}

/// The schema of a tool input: every object closed to fields it does not declare, unless it says otherwise.
pub fn input_schema<T: JsonSchema>() -> Value {
    fn close(value: &mut Value) {
        match value {
            Value::Object(object) => {
                if object.contains_key("properties") && !object.contains_key("additionalProperties") {
                    object.insert("additionalProperties".into(), Value::Bool(false));
                }
                object.values_mut().for_each(close);
            }
            Value::Array(items) => items.iter_mut().for_each(close),
            _ => {}
        }
    }
    let mut value = schema::<T>();
    close(&mut value);
    value
}

/// The paths of the fields `value` carries that a closed object of `schema` does not declare.
fn unknown_fields(value: &Value, schema: &Value, path: &str, found: &mut Vec<waypoint_api::FieldIssue>) {
    let issue = |field: String, message: &str| waypoint_api::FieldIssue {
        field,
        message: message.into(),
    };
    match value {
        Value::Object(object) => {
            let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
                return;
            };
            let is_closed = schema.get("additionalProperties") == Some(&Value::Bool(false));
            for (key, child) in object {
                let child_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                match properties.get(key) {
                    Some(child_schema) => unknown_fields(child, child_schema, &child_path, found),
                    // The accepted names go with the refusal: a client that deferred the schema of the tool
                    // corrects its call from the message alone, without loading it first.
                    None if is_closed => {
                        let mut accepted: Vec<&str> = properties.keys().map(String::as_str).collect();
                        accepted.sort_unstable();
                        let message = format!("unknown field; accepted fields: {}", accepted.join(", "));
                        found.push(issue(child_path, &message));
                    }
                    None => {}
                }
            }
        }
        // Serde fills a struct from an array by position: values guessed in the wrong order would land in
        // the wrong fields, and no name would be checked.
        Value::Array(_) if schema.get("properties").is_some() => found.push(issue(
            if path.is_empty() {
                "arguments".into()
            } else {
                path.to_owned()
            },
            "an object with named fields is expected: see the input schema of this tool",
        )),
        Value::Array(items) => {
            if let Some(item_schema) = schema.get("items") {
                for (index, item) in items.iter().enumerate() {
                    unknown_fields(item, item_schema, &format!("{path}[{index}]"), found);
                }
            }
        }
        _ => {}
    }
}

/// Parses the arguments of a tool. A field the schema does not declare is refused: a model that
/// guessed a name must not be told its write happened.
fn params<T: DeserializeOwned + JsonSchema>(arguments: Value) -> Result<T> {
    let arguments = if arguments.is_null() { json!({}) } else { arguments };
    let mut unknown = Vec::new();
    unknown_fields(&arguments, &input_schema::<T>(), "", &mut unknown);
    if !unknown.is_empty() {
        return Err(Error::Validation(unknown));
    }
    serde_json::from_value(arguments).map_err(|error| Error::invalid("arguments", error.to_string()))
}

fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// Runs one tool. Returns the structured answer and a one-line summary for the model.
pub fn call(ws: &Workspace, ctx: &ActorCtx, name: &str, arguments: Value) -> Result<(Value, String)> {
    match tools().into_iter().find(|tool| tool.name == name) {
        Some(tool) => (tool.run)(ws, ctx, arguments),
        None => Err(Error::not_found(format!("tool `{name}`"))),
    }
}
