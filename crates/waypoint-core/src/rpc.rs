// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! One method name and a JSON object per core operation: the single door the desktop shell and the
//! server open to the front, so neither holds a rule of its own.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use waypoint_api::{
    CaptureInput, ChecklistKind, ConfigFile, CustomFieldPatch, LabelPatch, LinkKind, MilestonePatch, MoveTicket,
    NewCustomField, NewLabel, NewMilestone, NewProject, NewRepository, NewStatus, NewTicket, NewTicketType,
    ProjectPatch, RepositoryPatch, SettingsPatch, StatusPatch, TicketFilter, TicketPatch, TicketTypePatch,
};

use crate::{ActorCtx, Error, Result, Workspace};

fn params<T: DeserializeOwned>(value: Value) -> Result<T> {
    let value = if value.is_null() { json!({}) } else { value };
    serde_json::from_value(value).map_err(|error| Error::invalid("params", error.to_string()))
}

fn out<T: serde::Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| Error::Storage(error.to_string()))
}

#[derive(Deserialize)]
struct Key {
    key: String,
}

#[derive(Deserialize)]
struct Id {
    id: String,
}

#[derive(Deserialize)]
struct Archive {
    key: Option<String>,
    id: Option<String>,
    archived: bool,
}

#[derive(Deserialize)]
struct Patch<T> {
    #[serde(alias = "key")]
    id: String,
    patch: T,
}

#[derive(Deserialize)]
struct After {
    id: String,
    after: Option<String>,
}

#[derive(Deserialize)]
struct ListProjects {
    #[serde(default)]
    include_archived: bool,
}

#[derive(Deserialize)]
struct ProjectRepository {
    project: String,
    repository: NewRepository,
}

#[derive(Deserialize)]
struct CreateTickets {
    project: String,
    tickets: Vec<NewTicket>,
}

#[derive(Deserialize)]
struct SetStatus {
    key: String,
    status: String,
    #[serde(default)]
    force: bool,
    reason: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    key: String,
    reason: Option<String>,
}

#[derive(Deserialize)]
struct AddComment {
    key: String,
    body: String,
}

#[derive(Deserialize)]
struct EditComment {
    id: String,
    body: String,
}

#[derive(Deserialize)]
struct AddChecklistItem {
    key: String,
    kind: ChecklistKind,
    text: String,
}

#[derive(Deserialize)]
struct UpdateChecklistItem {
    key: String,
    item_id: String,
    text: Option<String>,
    checked: Option<bool>,
    #[serde(default, deserialize_with = "waypoint_api::patch")]
    after: Option<Option<String>>,
}

#[derive(Deserialize)]
struct ChecklistItemRef {
    key: String,
    item_id: String,
}

#[derive(Deserialize)]
struct AddLink {
    key: String,
    url: String,
    kind: LinkKind,
    title: Option<String>,
}

#[derive(Deserialize)]
struct Dependency {
    key: String,
    depends_on: String,
}

#[derive(Deserialize)]
struct RemoveOption {
    field_id: String,
    option_id: String,
    replacement: Option<String>,
}

#[derive(Deserialize)]
struct ListMilestones {
    project: Option<String>,
}

#[derive(Deserialize)]
struct Search {
    text: String,
    #[serde(default)]
    include_closed: bool,
    limit: Option<u32>,
}

#[derive(Deserialize)]
struct ActivitySince {
    after: i64,
    limit: Option<u32>,
}

#[derive(Deserialize)]
struct Rename {
    id: String,
    display_name: String,
}

/// Every method name [`dispatch`] answers, for the entry points that list them.
pub const METHODS: &[&str] = &[
    "overview",
    "configuration",
    "list_projects",
    "get_project",
    "list_milestones",
    "list_tickets",
    "get_ticket",
    "ticket_activity",
    "search",
    "actors",
    "actor_activity",
    "activity_since",
    "last_activity_id",
    "export_config",
    "capture",
    "create_project",
    "update_project",
    "archive_project",
    "add_repository",
    "update_repository",
    "remove_repository",
    "create_milestone",
    "update_milestone",
    "archive_milestone",
    "move_milestone",
    "create_tickets",
    "update_ticket",
    "set_status",
    "move_ticket",
    "claim_ticket",
    "release_ticket",
    "add_comment",
    "edit_comment",
    "delete_comment",
    "add_checklist_item",
    "update_checklist_item",
    "remove_checklist_item",
    "add_link",
    "remove_link",
    "add_dependency",
    "remove_dependency",
    "delete_ticket",
    "restore_ticket",
    "empty_trash",
    "create_status",
    "update_status",
    "move_status",
    "create_ticket_type",
    "update_ticket_type",
    "create_custom_field",
    "update_custom_field",
    "delete_custom_field",
    "remove_field_option",
    "create_label",
    "update_label",
    "delete_label",
    "update_settings",
    "import_config",
    "rename_actor",
    "current_actor",
];

/// The methods that change what every member shares beyond the work itself: the global configuration,
/// the names of the actors and the emptying of the trash. A server keeps them to its administrators;
/// on the desktop the one person is the administrator.
pub const ADMIN_METHODS: &[&str] = &[
    "empty_trash",
    "create_status",
    "update_status",
    "move_status",
    "create_ticket_type",
    "update_ticket_type",
    "create_custom_field",
    "update_custom_field",
    "delete_custom_field",
    "remove_field_option",
    "update_settings",
    "import_config",
    "rename_actor",
];

/// Runs one operation of the core. Unknown methods are a validation error.
pub fn dispatch(ws: &Workspace, ctx: &ActorCtx, method: &str, input: Value) -> Result<Value> {
    match method {
        "overview" => out(ws.overview()?),
        "configuration" => out(ws.configuration()?),
        "list_projects" => out(ws.list_projects(params::<ListProjects>(input)?.include_archived)?),
        "get_project" => out(ws.get_project(&params::<Key>(input)?.key)?),
        "list_milestones" => out(ws.list_milestones(params::<ListMilestones>(input)?.project.as_deref())?),
        "list_tickets" => out(ws.list_tickets(&params::<TicketFilter>(input)?)?),
        "get_ticket" => out(ws.get_ticket(&params::<Key>(input)?.key)?),
        "ticket_activity" => out(ws.ticket_activity(&params::<Key>(input)?.key)?),
        "search" => {
            let p: Search = params(input)?;
            out(ws.search(&p.text, p.include_closed, p.limit.unwrap_or(20).min(100))?)
        }
        "actors" => out(ws.actors()?),
        "current_actor" => out(ws.current_actor(ctx)?),
        "actor_activity" => out(ws.actor_activity()?),
        "activity_since" => {
            let p: ActivitySince = params(input)?;
            out(ws.activity_since(p.after, p.limit.unwrap_or(500))?)
        }
        "last_activity_id" => out(ws.last_activity_id()?),
        "export_config" => out(ws.export_config()?),

        "capture" => out(ws.capture(ctx, params::<CaptureInput>(input)?)?),
        "create_project" => out(ws.create_project(ctx, params::<NewProject>(input)?)?),
        "update_project" => {
            let p: Patch<ProjectPatch> = params(input)?;
            out(ws.update_project(ctx, &p.id, p.patch)?)
        }
        "archive_project" => {
            let p: Archive = params(input)?;
            out(ws.archive_project(ctx, p.key.as_deref().unwrap_or_default(), p.archived)?)
        }
        "add_repository" => {
            let p: ProjectRepository = params(input)?;
            out(ws.add_repository(ctx, &p.project, p.repository)?)
        }
        "update_repository" => {
            let p: Patch<RepositoryPatch> = params(input)?;
            out(ws.update_repository(ctx, &p.id, p.patch)?)
        }
        "remove_repository" => out(ws.remove_repository(ctx, &params::<Id>(input)?.id)?),
        "create_milestone" => out(ws.create_milestone(ctx, params::<NewMilestone>(input)?)?),
        "update_milestone" => {
            let p: Patch<MilestonePatch> = params(input)?;
            out(ws.update_milestone(ctx, &p.id, p.patch)?)
        }
        "archive_milestone" => {
            let p: Archive = params(input)?;
            out(ws.archive_milestone(ctx, p.id.as_deref().unwrap_or_default(), p.archived)?)
        }
        "move_milestone" => {
            let p: After = params(input)?;
            out(ws.move_milestone(ctx, &p.id, p.after.as_deref())?)
        }
        "create_tickets" => {
            let p: CreateTickets = params(input)?;
            out(ws.create_tickets(ctx, &p.project, p.tickets)?)
        }
        "update_ticket" => {
            let p: Patch<TicketPatch> = params(input)?;
            out(ws.update_ticket(ctx, &p.id, p.patch)?)
        }
        "set_status" => {
            let p: SetStatus = params(input)?;
            out(ws.set_status(ctx, &p.key, &p.status, p.force, p.reason.as_deref())?)
        }
        "move_ticket" => out(ws.move_ticket(ctx, params::<MoveTicket>(input)?)?),
        "claim_ticket" => out(ws.claim_ticket(ctx, &params::<Key>(input)?.key)?),
        "release_ticket" => {
            let p: Release = params(input)?;
            out(ws.release_ticket(ctx, &p.key, p.reason.as_deref())?)
        }
        "add_comment" => {
            let p: AddComment = params(input)?;
            out(ws.add_comment(ctx, &p.key, &p.body)?)
        }
        "edit_comment" => {
            let p: EditComment = params(input)?;
            out(ws.edit_comment(ctx, &p.id, &p.body)?)
        }
        "delete_comment" => out(ws.delete_comment(ctx, &params::<Id>(input)?.id)?),
        "add_checklist_item" => {
            let p: AddChecklistItem = params(input)?;
            out(ws.add_checklist_item(ctx, &p.key, p.kind, &p.text)?)
        }
        "update_checklist_item" => {
            let p: UpdateChecklistItem = params(input)?;
            let after = p.after.as_ref().map(|a| a.as_deref());
            out(ws.update_checklist_item(ctx, &p.key, &p.item_id, p.text.as_deref(), p.checked, after)?)
        }
        "remove_checklist_item" => {
            let p: ChecklistItemRef = params(input)?;
            out(ws.remove_checklist_item(ctx, &p.key, &p.item_id)?)
        }
        "add_link" => {
            let p: AddLink = params(input)?;
            out(ws.add_link(ctx, &p.key, &p.url, p.kind, p.title.as_deref())?)
        }
        "remove_link" => out(ws.remove_link(ctx, &params::<Id>(input)?.id)?),
        "add_dependency" => {
            let p: Dependency = params(input)?;
            out(ws.add_dependency(ctx, &p.key, &p.depends_on)?)
        }
        "remove_dependency" => {
            let p: Dependency = params(input)?;
            out(ws.remove_dependency(ctx, &p.key, &p.depends_on)?)
        }
        "delete_ticket" => out(ws.delete_ticket(ctx, &params::<Key>(input)?.key)?),
        "restore_ticket" => out(ws.restore_ticket(ctx, &params::<Key>(input)?.key)?),
        "empty_trash" => out(ws.empty_trash(ctx)?),
        "create_status" => out(ws.create_status(ctx, params::<NewStatus>(input)?)?),
        "update_status" => {
            let p: Patch<StatusPatch> = params(input)?;
            out(ws.update_status(ctx, &p.id, p.patch)?)
        }
        "move_status" => {
            let p: After = params(input)?;
            out(ws.move_status(ctx, &p.id, p.after.as_deref())?)
        }
        "create_ticket_type" => out(ws.create_ticket_type(ctx, params::<NewTicketType>(input)?)?),
        "update_ticket_type" => {
            let p: Patch<TicketTypePatch> = params(input)?;
            out(ws.update_ticket_type(ctx, &p.id, p.patch)?)
        }
        "create_custom_field" => out(ws.create_custom_field(ctx, params::<NewCustomField>(input)?)?),
        "update_custom_field" => {
            let p: Patch<CustomFieldPatch> = params(input)?;
            out(ws.update_custom_field(ctx, &p.id, p.patch)?)
        }
        "delete_custom_field" => out(ws.delete_custom_field(ctx, &params::<Id>(input)?.id)?),
        "remove_field_option" => {
            let p: RemoveOption = params(input)?;
            out(ws.remove_field_option(ctx, &p.field_id, &p.option_id, p.replacement.as_deref())?)
        }
        "create_label" => out(ws.create_label(ctx, params::<NewLabel>(input)?)?),
        "update_label" => {
            let p: Patch<LabelPatch> = params(input)?;
            out(ws.update_label(ctx, &p.id, p.patch)?)
        }
        "delete_label" => out(ws.delete_label(ctx, &params::<Id>(input)?.id)?),
        "update_settings" => out(ws.update_settings(ctx, params::<SettingsPatch>(input)?)?),
        "import_config" => out(ws.import_config(ctx, params::<ConfigFile>(input)?)?),
        "rename_actor" => {
            let p: Rename = params(input)?;
            out(ws.rename_actor(ctx, &p.id, &p.display_name)?)
        }
        other => Err(Error::invalid("method", format!("unknown method `{other}`"))),
    }
}

#[cfg(test)]
mod tests {
    use super::METHODS;

    #[test]
    fn every_admin_method_is_a_method() {
        for method in super::ADMIN_METHODS {
            assert!(METHODS.contains(method), "{method} is not a method");
        }
    }

    #[test]
    fn every_listed_method_has_a_branch() {
        let source = include_str!("rpc.rs");
        for method in METHODS {
            assert!(source.contains(&format!("\"{method}\" =>")), "no branch for {method}");
        }
    }
}
