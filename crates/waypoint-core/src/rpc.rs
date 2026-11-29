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
    PreferencesPatch, ProjectPatch, RepositoryPatch, SettingsPatch, StatusPatch, TicketFilter, TicketPatch,
    TicketTypePatch,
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

/// Who may call a method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Anyone who reaches the workspace.
    Member,
    /// What every member shares beyond the work itself: the global configuration and the labels, the
    /// names of the actors and the emptying of the trash. A server keeps it to its administrators; on the desktop
    /// the one person is the administrator.
    Admin,
}

type Handler = fn(&Workspace, &ActorCtx, Value) -> Result<Value>;

struct Operation {
    name: &'static str,
    access: Access,
    run: Handler,
}

/// One line per method: its access, its name, and how its JSON object becomes a service call. The
/// name, the access and the call live together, so none of them can be forgotten.
macro_rules! operations {
    ($($access:ident $name:literal => |$ws:pat_param, $ctx:pat_param, $input:pat_param| $body:expr;)*) => {
        const OPERATIONS: &[Operation] = &[$(Operation {
            name: $name,
            access: Access::$access,
            run: |$ws, $ctx, $input| $body,
        }),*];
    };
}

operations! {
    Member "overview" => |ws, _, _| out(ws.overview()?);
    Member "configuration" => |ws, _, _| out(ws.configuration()?);
    Member "list_projects" => |ws, _, input| out(ws.list_projects(params::<ListProjects>(input)?.include_archived)?);
    Member "get_project" => |ws, _, input| out(ws.get_project(&params::<Key>(input)?.key)?);
    Member "list_milestones" => |ws, _, input| {
        let p: ListMilestones = params(input)?;
        out(ws.list_milestones(p.project.as_deref())?)
    };
    Member "list_tickets" => |ws, _, input| out(ws.list_tickets(&params::<TicketFilter>(input)?)?);
    Member "get_ticket" => |ws, _, input| out(ws.get_ticket(&params::<Key>(input)?.key)?);
    Member "ticket_activity" => |ws, _, input| out(ws.ticket_activity(&params::<Key>(input)?.key)?);
    Member "search" => |ws, _, input| {
        let p: Search = params(input)?;
        out(ws.search(&p.text, p.include_closed, p.limit.unwrap_or(20).min(100))?)
    };
    Member "actors" => |ws, _, _| out(ws.actors()?);
    Member "current_actor" => |ws, ctx, _| out(ws.current_actor(ctx)?);
    Member "my_preferences" => |ws, ctx, _| out(ws.my_preferences(ctx)?);
    Member "update_my_preferences" => |ws, ctx, input| out(ws.update_my_preferences(ctx, params::<PreferencesPatch>(input)?)?);
    Member "actor_activity" => |ws, _, _| out(ws.actor_activity()?);
    Member "activity_since" => |ws, _, input| {
        let p: ActivitySince = params(input)?;
        out(ws.activity_since(p.after, p.limit.unwrap_or(500))?)
    };
    Member "last_activity_id" => |ws, _, _| out(ws.last_activity_id()?);
    Member "export_config" => |ws, _, _| out(ws.export_config()?);
    Member "capture" => |ws, ctx, input| out(ws.capture(ctx, params::<CaptureInput>(input)?)?);
    Member "create_project" => |ws, ctx, input| out(ws.create_project(ctx, params::<NewProject>(input)?)?);
    Member "update_project" => |ws, ctx, input| {
        let p: Patch<ProjectPatch> = params(input)?;
        out(ws.update_project(ctx, &p.id, p.patch)?)
    };
    Member "archive_project" => |ws, ctx, input| {
        let p: Archive = params(input)?;
        out(ws.archive_project(ctx, p.key.as_deref().unwrap_or_default(), p.archived)?)
    };
    Member "add_repository" => |ws, ctx, input| {
        let p: ProjectRepository = params(input)?;
        out(ws.add_repository(ctx, &p.project, p.repository)?)
    };
    Member "update_repository" => |ws, ctx, input| {
        let p: Patch<RepositoryPatch> = params(input)?;
        out(ws.update_repository(ctx, &p.id, p.patch)?)
    };
    Member "remove_repository" => |ws, ctx, input| out(ws.remove_repository(ctx, &params::<Id>(input)?.id)?);
    Member "create_milestone" => |ws, ctx, input| out(ws.create_milestone(ctx, params::<NewMilestone>(input)?)?);
    Member "update_milestone" => |ws, ctx, input| {
        let p: Patch<MilestonePatch> = params(input)?;
        out(ws.update_milestone(ctx, &p.id, p.patch)?)
    };
    Member "archive_milestone" => |ws, ctx, input| {
        let p: Archive = params(input)?;
        out(ws.archive_milestone(ctx, p.id.as_deref().unwrap_or_default(), p.archived)?)
    };
    Member "move_milestone" => |ws, ctx, input| {
        let p: After = params(input)?;
        out(ws.move_milestone(ctx, &p.id, p.after.as_deref())?)
    };
    Member "create_tickets" => |ws, ctx, input| {
        let p: CreateTickets = params(input)?;
        out(ws.create_tickets(ctx, &p.project, p.tickets)?)
    };
    Member "update_ticket" => |ws, ctx, input| {
        let p: Patch<TicketPatch> = params(input)?;
        out(ws.update_ticket(ctx, &p.id, p.patch)?)
    };
    Member "set_status" => |ws, ctx, input| {
        let p: SetStatus = params(input)?;
        out(ws.set_status(ctx, &p.key, &p.status, p.force, p.reason.as_deref())?)
    };
    Member "move_ticket" => |ws, ctx, input| out(ws.move_ticket(ctx, params::<MoveTicket>(input)?)?);
    Member "claim_ticket" => |ws, ctx, input| out(ws.claim_ticket(ctx, &params::<Key>(input)?.key)?);
    Member "release_ticket" => |ws, ctx, input| {
        let p: Release = params(input)?;
        out(ws.release_ticket(ctx, &p.key, p.reason.as_deref())?)
    };
    Member "add_comment" => |ws, ctx, input| {
        let p: AddComment = params(input)?;
        out(ws.add_comment(ctx, &p.key, &p.body)?)
    };
    Member "edit_comment" => |ws, ctx, input| {
        let p: EditComment = params(input)?;
        out(ws.edit_comment(ctx, &p.id, &p.body)?)
    };
    Member "delete_comment" => |ws, ctx, input| out(ws.delete_comment(ctx, &params::<Id>(input)?.id)?);
    Member "add_checklist_item" => |ws, ctx, input| {
        let p: AddChecklistItem = params(input)?;
        out(ws.add_checklist_item(ctx, &p.key, p.kind, &p.text)?)
    };
    Member "update_checklist_item" => |ws, ctx, input| {
        let p: UpdateChecklistItem = params(input)?;
        let after = p.after.as_ref().map(|a| a.as_deref());
        out(ws.update_checklist_item(ctx, &p.key, &p.item_id, p.text.as_deref(), p.checked, after)?)
    };
    Member "remove_checklist_item" => |ws, ctx, input| {
        let p: ChecklistItemRef = params(input)?;
        out(ws.remove_checklist_item(ctx, &p.key, &p.item_id)?)
    };
    Member "add_link" => |ws, ctx, input| {
        let p: AddLink = params(input)?;
        out(ws.add_link(ctx, &p.key, &p.url, p.kind, p.title.as_deref())?)
    };
    Member "remove_link" => |ws, ctx, input| out(ws.remove_link(ctx, &params::<Id>(input)?.id)?);
    Member "add_dependency" => |ws, ctx, input| {
        let p: Dependency = params(input)?;
        out(ws.add_dependency(ctx, &p.key, &p.depends_on)?)
    };
    Member "remove_dependency" => |ws, ctx, input| {
        let p: Dependency = params(input)?;
        out(ws.remove_dependency(ctx, &p.key, &p.depends_on)?)
    };
    Member "delete_ticket" => |ws, ctx, input| out(ws.delete_ticket(ctx, &params::<Key>(input)?.key)?);
    Member "restore_ticket" => |ws, ctx, input| out(ws.restore_ticket(ctx, &params::<Key>(input)?.key)?);
    Admin "empty_trash" => |ws, ctx, _| out(ws.empty_trash(ctx)?);
    Admin "create_status" => |ws, ctx, input| out(ws.create_status(ctx, params::<NewStatus>(input)?)?);
    Admin "update_status" => |ws, ctx, input| {
        let p: Patch<StatusPatch> = params(input)?;
        out(ws.update_status(ctx, &p.id, p.patch)?)
    };
    Admin "move_status" => |ws, ctx, input| {
        let p: After = params(input)?;
        out(ws.move_status(ctx, &p.id, p.after.as_deref())?)
    };
    Admin "create_ticket_type" => |ws, ctx, input| out(ws.create_ticket_type(ctx, params::<NewTicketType>(input)?)?);
    Admin "update_ticket_type" => |ws, ctx, input| {
        let p: Patch<TicketTypePatch> = params(input)?;
        out(ws.update_ticket_type(ctx, &p.id, p.patch)?)
    };
    Admin "create_custom_field" => |ws, ctx, input| out(ws.create_custom_field(ctx, params::<NewCustomField>(input)?)?);
    Admin "update_custom_field" => |ws, ctx, input| {
        let p: Patch<CustomFieldPatch> = params(input)?;
        out(ws.update_custom_field(ctx, &p.id, p.patch)?)
    };
    Admin "delete_custom_field" => |ws, ctx, input| out(ws.delete_custom_field(ctx, &params::<Id>(input)?.id)?);
    Admin "remove_field_option" => |ws, ctx, input| {
        let p: RemoveOption = params(input)?;
        out(ws.remove_field_option(ctx, &p.field_id, &p.option_id, p.replacement.as_deref())?)
    };
    Admin "create_label" => |ws, ctx, input| out(ws.create_label(ctx, params::<NewLabel>(input)?)?);
    Admin "update_label" => |ws, ctx, input| {
        let p: Patch<LabelPatch> = params(input)?;
        out(ws.update_label(ctx, &p.id, p.patch)?)
    };
    Admin "delete_label" => |ws, ctx, input| out(ws.delete_label(ctx, &params::<Id>(input)?.id)?);
    Admin "update_settings" => |ws, ctx, input| out(ws.update_settings(ctx, params::<SettingsPatch>(input)?)?);
    Admin "import_config" => |ws, ctx, input| out(ws.import_config(ctx, params::<ConfigFile>(input)?)?);
    Admin "rename_actor" => |ws, ctx, input| {
        let p: Rename = params(input)?;
        out(ws.rename_actor(ctx, &p.id, &p.display_name)?)
    };
}

fn operation(method: &str) -> Option<&'static Operation> {
    OPERATIONS.iter().find(|operation| operation.name == method)
}

/// Every method name [`dispatch`] answers, for the entry points that list them.
pub fn methods() -> impl Iterator<Item = &'static str> {
    OPERATIONS.iter().map(|operation| operation.name)
}

/// The access a method needs; `None` for a method that does not exist.
pub fn access(method: &str) -> Option<Access> {
    operation(method).map(|operation| operation.access)
}

/// Runs one operation of the core. Unknown methods are a validation error.
pub fn dispatch(ws: &Workspace, ctx: &ActorCtx, method: &str, input: Value) -> Result<Value> {
    match operation(method) {
        Some(operation) => (operation.run)(ws, ctx, input),
        None => Err(Error::invalid("method", format!("unknown method `{method}`"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_method_is_declared_once() {
        let mut names: Vec<&str> = methods().collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count, "a method is declared twice");
    }

    /// The server refuses exactly these to a member who is not an administrator: a change here is a
    /// change of who may do what, never a side effect.
    #[test]
    fn the_admin_methods_are_the_configuration_the_names_and_the_trash() {
        let admin: Vec<&str> = methods().filter(|m| access(m) == Some(Access::Admin)).collect();
        assert_eq!(admin, ADMIN);
        assert_eq!(access("list_tickets"), Some(Access::Member));
        assert_eq!(access("no_such_method"), None);
    }

    const ADMIN: [&str; 16] = [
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
    ];
}
