// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The storage boundary: the rows the core reads and writes, and the trait a backend implements.
//!
//! The services hold every rule; a store only persists rows and answers the queries the views need.

use waypoint_api::{
    Actor, Category, ChecklistItem, CustomField, Label, Link, MilestoneState, Preferences, Priority, Repository,
    Status, TicketFilter, TicketType,
};

use crate::Result;

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectRow {
    pub id: String,
    pub key: String,
    pub name: String,
    pub description: String,
    pub color: String,
    pub icon: String,
    pub default_type_id: Option<String>,
    pub is_favorite: bool,
    pub ticket_seq: u32,
    pub archived_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MilestoneRow {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub goal: String,
    pub start_date: Option<String>,
    pub target_date: Option<String>,
    pub state: MilestoneState,
    pub position: String,
    pub archived_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TicketRow {
    pub id: String,
    pub project_id: Option<String>,
    pub number: u32,
    pub title: String,
    pub description: String,
    pub type_id: String,
    pub status_id: String,
    pub priority: Priority,
    pub milestone_id: Option<String>,
    pub repository_id: Option<String>,
    pub blocked_manual: bool,
    pub blocked_reason: Option<String>,
    pub position: String,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
    pub status_changed_at: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub deleted_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommentRow {
    pub id: String,
    pub ticket_id: String,
    pub author_id: String,
    pub body: String,
    pub created_at: String,
    pub edited_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActivityRow {
    pub id: i64,
    pub actor_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub ticket_id: Option<String>,
    pub project_id: Option<String>,
    pub kind: String,
    pub payload: serde_json::Value,
    pub created_at: String,
}

/// What a ticket list needs beyond the row, gathered in one pass by the store.
#[derive(Debug, Clone, PartialEq)]
pub struct TicketListRow {
    pub ticket: TicketRow,
    pub project_key: Option<String>,
    pub category: Category,
    pub criteria_done: u32,
    pub criteria_total: u32,
    pub subtasks_done: u32,
    pub subtasks_total: u32,
    /// Dependencies that hold back the start of the ticket: not yet closed, and not in progress with a
    /// merge request (`rules::is_stacked_dependency`).
    pub open_dependencies: u32,
    pub assignee_ids: Vec<String>,
    pub label_ids: Vec<String>,
}

/// Where a ticket list resolved its filter: ids, not names, so the store never interprets a rule.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TicketQuery {
    pub project_id: Option<String>,
    pub without_project: bool,
    pub categories: Vec<Category>,
    pub status_id: Option<String>,
    pub milestone_id: Option<String>,
    pub label_id: Option<String>,
    pub assignee_id: Option<String>,
    pub repository_id: Option<String>,
    pub type_id: Option<String>,
    pub priority: Option<Priority>,
    pub text: Option<String>,
    pub include_deleted: bool,
    pub only_deleted: bool,
    /// Ticket ids to restrict to, when the caller already knows them.
    pub ids: Option<Vec<String>>,
}

impl TicketQuery {
    pub fn from_filter_text(filter: &TicketFilter) -> Option<String> {
        filter
            .query
            .as_ref()
            .map(|q| q.trim().to_owned())
            .filter(|q| !q.is_empty())
    }
}

/// One transaction. Writes are only allowed in a transaction opened with [`Store::write`].
pub trait Tx {
    // Actors
    fn actors(&self) -> Result<Vec<Actor>>;
    fn insert_actor(&mut self, actor: &Actor) -> Result<()>;
    /// `None` when the actor never chose: it follows the system.
    fn preferences(&self, actor_id: &str) -> Result<Option<Preferences>>;
    fn set_preferences(&mut self, actor_id: &str, preferences: &Preferences) -> Result<()>;

    // Settings
    fn setting(&self, key: &str) -> Result<Option<serde_json::Value>>;
    fn set_setting(&mut self, key: &str, value: &serde_json::Value) -> Result<()>;

    // Configuration
    fn statuses(&self) -> Result<Vec<Status>>;
    fn upsert_status(&mut self, status: &Status) -> Result<()>;
    fn ticket_types(&self) -> Result<Vec<TicketType>>;
    fn upsert_ticket_type(&mut self, ticket_type: &TicketType) -> Result<()>;
    fn custom_fields(&self) -> Result<Vec<CustomField>>;
    fn upsert_custom_field(&mut self, field: &CustomField) -> Result<()>;
    fn labels(&self) -> Result<Vec<Label>>;
    fn upsert_label(&mut self, label: &Label) -> Result<()>;
    fn delete_label(&mut self, id: &str) -> Result<()>;

    // Projects
    fn projects(&self) -> Result<Vec<ProjectRow>>;
    fn upsert_project(&mut self, project: &ProjectRow) -> Result<()>;
    fn repositories(&self) -> Result<Vec<Repository>>;
    fn upsert_repository(&mut self, repository: &Repository) -> Result<()>;
    fn delete_repository(&mut self, id: &str) -> Result<()>;
    /// Ticket counts by project (`None` for the Inbox) and category, deleted tickets left out.
    fn category_counts(&self) -> Result<Vec<(Option<String>, Category, u32)>>;
    /// Time of the last activity entry of each project.
    fn last_activity(&self) -> Result<Vec<(String, String)>>;
    /// Activity entries per project and day (`YYYY-MM-DD`) since `since`.
    fn activity_per_day(&self, since: &str) -> Result<Vec<(String, String, u32)>>;

    // Milestones
    fn milestones(&self, project_id: Option<&str>) -> Result<Vec<MilestoneRow>>;
    fn upsert_milestone(&mut self, milestone: &MilestoneRow) -> Result<()>;
    /// Done and total tickets of each milestone, deleted and cancelled tickets left out.
    fn milestone_progress(&self) -> Result<Vec<(String, u32, u32)>>;

    // Tickets
    fn ticket(&self, id: &str) -> Result<Option<TicketRow>>;
    fn ticket_by_number(&self, project_id: Option<&str>, number: u32) -> Result<Option<TicketRow>>;
    fn ticket_by_alias(&self, key: &str) -> Result<Option<TicketRow>>;
    fn aliases(&self, ticket_id: &str) -> Result<Vec<String>>;
    fn insert_alias(&mut self, key: &str, ticket_id: &str) -> Result<()>;
    /// The projects (None for the Inbox) holding a ticket that an old `KEY-n` alias under this key leads to.
    fn key_alias_owners(&self, project_key: &str) -> Result<Vec<Option<String>>>;
    fn insert_ticket(&mut self, ticket: &TicketRow) -> Result<()>;
    fn update_ticket(&mut self, ticket: &TicketRow) -> Result<()>;
    /// Moves a ready, unblocked ticket to `status_id` at `position` in one conditional statement; false if it
    /// no longer qualifies.
    fn claim(&mut self, ticket_id: &str, status_id: &str, position: &str, now: &str) -> Result<bool>;
    fn hard_delete_ticket(&mut self, id: &str) -> Result<()>;
    fn list_tickets(&self, query: &TicketQuery) -> Result<Vec<TicketListRow>>;
    /// The last position in a status column, to append after it; trashed tickets count, as a restore keeps its place.
    fn last_position(&self, project_id: Option<&str>, status_id: &str) -> Result<Option<String>>;
    fn max_inbox_number(&self) -> Result<u32>;

    // Ticket parts
    fn checklist(&self, ticket_id: &str) -> Result<Vec<ChecklistItem>>;
    fn checklist_owner(&self, item_id: &str) -> Result<Option<String>>;
    fn upsert_checklist_item(&mut self, ticket_id: &str, item: &ChecklistItem) -> Result<()>;
    fn delete_checklist_item(&mut self, id: &str) -> Result<()>;
    /// Ticket ids `ticket_id` depends on.
    fn dependencies(&self, ticket_id: &str) -> Result<Vec<String>>;
    /// Ticket ids that depend on `ticket_id`.
    fn dependents(&self, ticket_id: &str) -> Result<Vec<String>>;
    fn all_dependencies(&self) -> Result<Vec<(String, String)>>;
    fn insert_dependency(&mut self, ticket_id: &str, depends_on_id: &str) -> Result<()>;
    fn delete_dependency(&mut self, ticket_id: &str, depends_on_id: &str) -> Result<()>;
    fn assignees(&self, ticket_id: &str) -> Result<Vec<String>>;
    fn insert_assignee(&mut self, ticket_id: &str, actor_id: &str, by: &str, now: &str) -> Result<()>;
    fn delete_assignee(&mut self, ticket_id: &str, actor_id: &str) -> Result<()>;
    fn ticket_labels(&self, ticket_id: &str) -> Result<Vec<String>>;
    fn insert_ticket_label(&mut self, ticket_id: &str, label_id: &str) -> Result<()>;
    fn delete_ticket_label(&mut self, ticket_id: &str, label_id: &str) -> Result<()>;
    fn links(&self, ticket_id: &str) -> Result<Vec<Link>>;
    fn link_owner(&self, link_id: &str) -> Result<Option<String>>;
    fn insert_link(&mut self, ticket_id: &str, link: &Link) -> Result<()>;
    fn delete_link(&mut self, id: &str) -> Result<()>;
    fn comments(&self, ticket_id: &str) -> Result<Vec<CommentRow>>;
    fn comment(&self, id: &str) -> Result<Option<CommentRow>>;
    fn upsert_comment(&mut self, comment: &CommentRow) -> Result<()>;
    fn delete_comment(&mut self, id: &str) -> Result<()>;
    /// Field values of one ticket, by field id.
    fn field_values(&self, ticket_id: &str) -> Result<Vec<(String, serde_json::Value)>>;
    /// Field values of several tickets at once: `(ticket_id, field_id, value)`.
    fn field_values_of(&self, ticket_ids: &[String]) -> Result<Vec<(String, String, serde_json::Value)>>;
    fn set_field_value(&mut self, ticket_id: &str, field_id: &str, value: Option<&serde_json::Value>) -> Result<()>;
    /// Every value of one field: `(ticket_id, value)`.
    fn values_of_field(&self, field_id: &str) -> Result<Vec<(String, serde_json::Value)>>;

    // Activity
    fn insert_activity(&mut self, activity: &ActivityRow) -> Result<i64>;
    fn activity_since(&self, after_id: i64, limit: u32) -> Result<Vec<ActivityRow>>;
    fn ticket_activity(&self, ticket_id: &str) -> Result<Vec<ActivityRow>>;
    fn last_activity_id(&self) -> Result<i64>;
    /// Number of entries and time of the last one, per actor.
    fn activity_per_actor(&self) -> Result<Vec<(String, u32, String)>>;
}

/// A storage backend. `read` and `write` run a closure in one transaction; `write` takes the write
/// lock up front (`BEGIN IMMEDIATE` on SQLite) so two processes never interleave their checks.
pub trait Store: Send + Sync {
    fn read(&self, work: &mut dyn FnMut(&dyn Tx) -> Result<()>) -> Result<()>;
    fn write(&self, work: &mut dyn FnMut(&mut dyn Tx) -> Result<()>) -> Result<()>;
    /// A number that changes whenever another connection commits (`PRAGMA data_version`).
    fn data_version(&self) -> Result<i64>;
}
