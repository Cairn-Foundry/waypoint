// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The data transfer types every entry point shares: the desktop front, the MCP server and the CLI.
//!
//! The Rust here is the only description of the contract: the TypeScript of `front/client` and
//! the JSON schemas of `crates/waypoint-mcp/contract` are generated from it.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub mod errors;
pub use errors::{ErrorBody, ErrorCode, FieldIssue};

/// Reads a field that may be absent (leave unchanged), `null` (clear) or a value (set).
pub fn patch<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Drops the `default` of a field read with [`patch`]: there `null` clears and absent leaves unchanged,
/// so a client that fills a schema's defaults in would clear the field on every patch.
pub fn no_default(schema: &mut schemars::Schema) {
    schema.remove("default");
}

macro_rules! dto {
    ($($item:item)*) => {
        $(
            #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
            #[cfg_attr(test, derive(ts_rs::TS))]
            $item
        )*
    };
}

macro_rules! choice {
    ($($item:item)*) => {
        $(
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
            #[cfg_attr(test, derive(ts_rs::TS))]
            #[serde(rename_all = "snake_case")]
            $item
        )*
    };
}

choice! {
    /// The six fixed categories every status belongs to. The logic reads the category, never a name.
    pub enum Category {
        Triage,
        Draft,
        Ready,
        InProgress,
        Done,
        Cancelled,
    }

    pub enum Priority {
        None,
        Low,
        Medium,
        High,
        Urgent,
    }

    pub enum ActorKind {
        Human,
        Agent,
    }

    pub enum MilestoneState {
        Planned,
        Active,
        Done,
        Cancelled,
    }

    pub enum ChecklistKind {
        Criterion,
        Subtask,
    }

    pub enum LinkKind {
        MergeRequest,
        Document,
        Other,
    }

    pub enum FieldType {
        Text,
        LongText,
        Number,
        Date,
        Select,
        MultiSelect,
        Checkbox,
        Url,
        Actor,
    }

    /// The rules of the Definition of Ready, in the order they are shown.
    pub enum DorRule {
        Project,
        Description,
        AcceptanceCriterion,
        Repository,
        Milestone,
        RequiredFields,
    }
}

impl Category {
    pub const ALL: [Category; 6] = [
        Category::Triage,
        Category::Draft,
        Category::Ready,
        Category::InProgress,
        Category::Done,
        Category::Cancelled,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Category::Triage => "triage",
            Category::Draft => "draft",
            Category::Ready => "ready",
            Category::InProgress => "in_progress",
            Category::Done => "done",
            Category::Cancelled => "cancelled",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|category| category.as_str() == value)
    }

    /// Done and cancelled close a ticket: they set `completed_at` and unblock what depends on it.
    pub fn is_closed(self) -> bool {
        matches!(self, Category::Done | Category::Cancelled)
    }
}

impl Priority {
    pub const ALL: [Priority; 5] = [
        Priority::None,
        Priority::Low,
        Priority::Medium,
        Priority::High,
        Priority::Urgent,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Priority::None => "none",
            Priority::Low => "low",
            Priority::Medium => "medium",
            Priority::High => "high",
            Priority::Urgent => "urgent",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|priority| priority.as_str() == value)
    }

    /// Higher first when sorting work.
    pub fn rank(self) -> u8 {
        match self {
            Priority::Urgent => 4,
            Priority::High => 3,
            Priority::Medium => 2,
            Priority::Low => 1,
            Priority::None => 0,
        }
    }
}

macro_rules! str_enum {
    ($ty:ty { $($variant:ident => $text:literal),* $(,)? }) => {
        impl $ty {
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),* }
            }
            pub fn parse(value: &str) -> Option<Self> {
                match value { $($text => Some(Self::$variant),)* _ => None }
            }
        }
    };
}

str_enum!(ActorKind { Human => "human", Agent => "agent" });
str_enum!(MilestoneState { Planned => "planned", Active => "active", Done => "done", Cancelled => "cancelled" });
str_enum!(ChecklistKind { Criterion => "criterion", Subtask => "subtask" });
str_enum!(LinkKind { MergeRequest => "merge_request", Document => "document", Other => "other" });
str_enum!(FieldType {
    Text => "text", LongText => "long_text", Number => "number", Date => "date", Select => "select",
    MultiSelect => "multi_select", Checkbox => "checkbox", Url => "url", Actor => "actor",
});
str_enum!(DorRule {
    Project => "project", Description => "description", AcceptanceCriterion => "acceptance_criterion",
    Repository => "repository", Milestone => "milestone", RequiredFields => "required_fields",
});

dto! {
    pub struct Actor {
        pub id: String,
        pub kind: ActorKind,
        pub handle: String,
        pub display_name: String,
        pub created_at: String,
    }

    pub struct Repository {
        pub id: String,
        pub project_id: String,
        pub name: String,
        pub remote_url: String,
        pub local_path: Option<String>,
        pub default_branch: String,
    }

    /// How many open and closed tickets a project holds in each category.
    #[derive(Default)]
    pub struct CategoryCounts {
        pub triage: u32,
        pub draft: u32,
        pub ready: u32,
        pub in_progress: u32,
        pub done: u32,
        pub cancelled: u32,
    }

    pub struct Project {
        pub id: String,
        pub key: String,
        pub name: String,
        pub description: String,
        pub color: String,
        pub icon: String,
        pub default_type_id: Option<String>,
        pub is_favorite: bool,
        pub archived_at: Option<String>,
        pub created_at: String,
        pub repositories: Vec<Repository>,
        pub counts: CategoryCounts,
        pub last_activity_at: Option<String>,
        pub is_stale: bool,
    }

    pub struct ProjectDetail {
        pub project: Project,
        pub milestones: Vec<Milestone>,
        /// The labels a ticket of this project may carry: global ones and its own.
        pub labels: Vec<Label>,
    }

    /// An actor with what it did, for the integrations screen.
    pub struct ActorActivity {
        pub actor: Actor,
        pub actions: u32,
        pub last_seen_at: Option<String>,
    }

    pub struct Progress {
        pub done: u32,
        pub total: u32,
    }

    pub struct Milestone {
        pub id: String,
        pub project_id: String,
        pub project_key: String,
        pub name: String,
        pub goal: String,
        pub start_date: Option<String>,
        pub target_date: Option<String>,
        pub state: MilestoneState,
        pub position: String,
        pub archived_at: Option<String>,
        pub progress: Progress,
        pub is_late: bool,
    }

    pub struct Status {
        pub id: String,
        pub category: Category,
        pub name: String,
        pub color: String,
        pub position: String,
        pub is_default: bool,
        pub archived_at: Option<String>,
    }

    pub struct TicketType {
        pub id: String,
        pub name: String,
        pub icon: String,
        pub color: String,
        pub template: String,
        pub position: String,
        pub archived_at: Option<String>,
    }

    pub struct SelectOption {
        pub id: String,
        pub name: String,
        pub color: String,
    }

    pub struct CustomField {
        pub id: String,
        pub key: String,
        pub name: String,
        pub field_type: FieldType,
        pub options: Vec<SelectOption>,
        /// Empty means every type.
        pub type_ids: Vec<String>,
        pub required_for_ready: bool,
        pub show_on_card: bool,
        pub position: String,
        pub archived_at: Option<String>,
    }

    pub struct Label {
        pub id: String,
        /// `None` for a label every project shares.
        pub project_id: Option<String>,
        pub name: String,
        pub color: String,
    }

    // A field missing from stored settings takes its default: a later version may add one without
    // resetting what a workspace chose.
    #[serde(default)]
    pub struct DorSettings {
        pub description: bool,
        pub acceptance_criterion: bool,
        pub repository: bool,
        pub milestone: bool,
    }

    #[serde(default)]
    pub struct Settings {
        pub dor: DorSettings,
        pub stale_ticket_days: u32,
        pub stale_project_days: u32,
        pub capture_shortcut: String,
    }

    /// What one person chooses for themselves, never shared with the other members.
    pub struct Preferences {
        /// `system`, `light` or `dark`.
        pub theme: String,
        /// `system`, `en` or `fr`.
        pub language: String,
    }

    pub struct Configuration {
        pub statuses: Vec<Status>,
        pub types: Vec<TicketType>,
        pub custom_fields: Vec<CustomField>,
        pub labels: Vec<Label>,
        pub settings: Settings,
        pub limits: Limits,
        /// The DoR rules that apply now, in order.
        pub active_dor_rules: Vec<DorRule>,
    }

    /// Guards that keep the tool readable, constants of the core.
    pub struct Limits {
        pub statuses_per_category: u32,
        pub ticket_types: u32,
        pub active_custom_fields: u32,
        pub fields_on_card: u32,
    }

    pub struct DorCheck {
        pub rule: DorRule,
        pub is_met: bool,
        /// For `required_fields`: the keys still empty.
        pub missing_fields: Vec<String>,
    }

    pub struct DorReport {
        pub is_met: bool,
        pub checks: Vec<DorCheck>,
    }

    pub struct ActorRef {
        pub id: String,
        pub kind: ActorKind,
        pub handle: String,
        pub display_name: String,
    }

    pub struct TicketRef {
        pub key: String,
        pub title: String,
        pub category: Category,
    }

    pub struct ChecklistItem {
        pub id: String,
        pub kind: ChecklistKind,
        pub text: String,
        pub checked: bool,
        pub position: String,
    }

    pub struct Link {
        pub id: String,
        pub kind: LinkKind,
        pub url: String,
        pub title: String,
    }

    pub struct Comment {
        pub id: String,
        pub author: ActorRef,
        pub body: String,
        pub created_at: String,
        pub edited_at: Option<String>,
    }

    /// A ticket as lists, boards and the MCP list show it.
    pub struct TicketSummary {
        pub id: String,
        pub key: String,
        pub title: String,
        pub project_id: Option<String>,
        pub project_key: Option<String>,
        pub type_id: String,
        pub status_id: String,
        pub category: Category,
        pub priority: Priority,
        pub milestone_id: Option<String>,
        pub repository_id: Option<String>,
        pub assignees: Vec<ActorRef>,
        pub label_ids: Vec<String>,
        pub is_blocked: bool,
        pub is_stale: bool,
        /// False when a ready ticket no longer meets the DoR: it shows a warning badge.
        pub is_dor_met: bool,
        pub criteria_done: u32,
        pub criteria_total: u32,
        pub subtasks_done: u32,
        pub subtasks_total: u32,
        /// Values of the custom fields shown on cards, by key.
        pub card_fields: BTreeMap<String, Value>,
        pub position: String,
        pub created_at: String,
        pub updated_at: String,
        pub status_changed_at: String,
    }

    pub struct Ticket {
        pub id: String,
        pub key: String,
        pub title: String,
        pub description: String,
        pub project_id: Option<String>,
        pub project_key: Option<String>,
        pub type_id: String,
        pub status_id: String,
        pub category: Category,
        pub priority: Priority,
        pub milestone_id: Option<String>,
        pub repository: Option<Repository>,
        pub blocked_manual: bool,
        pub blocked_reason: Option<String>,
        pub is_blocked: bool,
        pub is_stale: bool,
        pub position: String,
        pub created_by: ActorRef,
        pub created_at: String,
        pub updated_at: String,
        pub status_changed_at: String,
        pub started_at: Option<String>,
        pub completed_at: Option<String>,
        pub deleted_at: Option<String>,
        pub assignees: Vec<ActorRef>,
        pub labels: Vec<Label>,
        pub checklist: Vec<ChecklistItem>,
        pub depends_on: Vec<TicketRef>,
        pub blocks: Vec<TicketRef>,
        pub links: Vec<Link>,
        pub custom_fields: BTreeMap<String, Value>,
        pub dor: DorReport,
        pub comments: Vec<Comment>,
        /// Earlier keys that still resolve to this ticket.
        pub aliases: Vec<String>,
    }

    pub struct Activity {
        pub id: i64,
        pub actor: ActorRef,
        pub entity_type: String,
        pub entity_id: String,
        pub ticket_id: Option<String>,
        pub project_id: Option<String>,
        pub kind: String,
        pub payload: Value,
        pub created_at: String,
    }

    pub struct Page<T> {
        pub items: Vec<T>,
        /// Pass it back to read the next page; `None` on the last one.
        pub next_cursor: Option<String>,
        pub total: u32,
    }

    #[derive(Default)]
    pub struct TicketFilter {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub project: Option<String>,
        /// Only tickets without a project (the bare Inbox).
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub without_project: Option<bool>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub category: Option<Vec<Category>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub status: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub milestone: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub label: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub assignee: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub repository: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub r#type: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub priority: Option<Priority>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub blocked: Option<bool>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub query: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        /// Only the tickets in the trash.
        pub in_trash: Option<bool>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub limit: Option<u32>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub cursor: Option<String>,
    }

    pub struct OverviewProject {
        pub project: Project,
        pub active_milestone: Option<Milestone>,
        /// Number of activity entries per day for the last 14 days, oldest first.
        pub heat: Vec<u32>,
        pub next_ready: Option<TicketSummary>,
    }

    pub struct WatchItem {
        /// `stale_ticket`, `blocked_ticket`, `stale_project` or `late_milestone`.
        pub kind: String,
        pub project_key: Option<String>,
        pub ticket_key: Option<String>,
        pub milestone_id: Option<String>,
        pub title: String,
        pub days: u32,
    }

    pub struct Overview {
        pub projects: Vec<OverviewProject>,
        pub ready: Vec<TicketSummary>,
        pub in_progress: Vec<TicketSummary>,
        pub watch: Vec<WatchItem>,
        pub inbox_count: u32,
        pub milestones: Vec<Milestone>,
    }

    pub struct NewRepository {
        pub name: String,
        pub remote_url: String,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub local_path: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub default_branch: Option<String>,
    }

    pub struct NewProject {
        pub key: String,
        pub name: String,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub description: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub color: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub icon: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub repositories: Option<Vec<NewRepository>>,
    }

    pub struct ProjectPatch {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub key: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub name: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub description: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub color: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub icon: Option<String>,
        #[serde(default, deserialize_with = "patch")]
        #[schemars(transform = no_default)]
        #[cfg_attr(test, ts(optional))]
        pub default_type_id: Option<Option<String>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub is_favorite: Option<bool>,
    }

    pub struct RepositoryPatch {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub name: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub remote_url: Option<String>,
        #[serde(default, deserialize_with = "patch")]
        #[schemars(transform = no_default)]
        #[cfg_attr(test, ts(optional))]
        pub local_path: Option<Option<String>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub default_branch: Option<String>,
    }

    pub struct NewMilestone {
        pub project: String,
        pub name: String,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub goal: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub start_date: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub target_date: Option<String>,
    }

    pub struct MilestonePatch {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub name: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub goal: Option<String>,
        #[serde(default, deserialize_with = "patch")]
        #[schemars(transform = no_default)]
        #[cfg_attr(test, ts(optional))]
        pub start_date: Option<Option<String>>,
        #[serde(default, deserialize_with = "patch")]
        #[schemars(transform = no_default)]
        #[cfg_attr(test, ts(optional))]
        pub target_date: Option<Option<String>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub state: Option<MilestoneState>,
    }

    /// One ticket of a `create_tickets` batch.
    pub struct NewTicket {
        pub title: String,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub description: Option<String>,
        /// Name or id of a ticket type; the project default when absent.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub r#type: Option<String>,
        /// Name or id of a status; the default draft status when absent.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub status: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub priority: Option<Priority>,
        /// Name or id of a milestone of the project.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub milestone: Option<String>,
        /// Name or id of a repository of the project.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub repository: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub acceptance_criteria: Option<Vec<String>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub subtasks: Option<Vec<String>>,
        /// Label names. An unknown name creates a project label only when an administrator gives it; for
        /// anyone else, an agent included, it fails with `validation_failed`.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub labels: Option<Vec<String>>,
        /// Values by custom field key.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub custom_fields: Option<BTreeMap<String, Value>>,
        /// Existing keys (`SNOW-9`) or references local to the batch (`#1` is the first ticket).
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub depends_on: Option<Vec<String>>,
        /// Handles of actors to assign.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub assignees: Option<Vec<String>>,
    }

    pub struct TicketPatch {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub title: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub description: Option<String>,
        /// Acceptance criteria to append.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub add_acceptance_criteria: Option<Vec<String>>,
        /// Subtasks to append.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub add_subtasks: Option<Vec<String>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub r#type: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub priority: Option<Priority>,
        /// Key of the project to move the ticket to; it gets a new key and keeps the old one as an alias.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub project: Option<String>,
        #[serde(default, deserialize_with = "patch")]
        #[schemars(transform = no_default)]
        #[cfg_attr(test, ts(optional))]
        pub milestone: Option<Option<String>>,
        #[serde(default, deserialize_with = "patch")]
        #[schemars(transform = no_default)]
        #[cfg_attr(test, ts(optional))]
        pub repository: Option<Option<String>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub blocked_manual: Option<bool>,
        #[serde(default, deserialize_with = "patch")]
        #[schemars(transform = no_default)]
        #[cfg_attr(test, ts(optional))]
        pub blocked_reason: Option<Option<String>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub add_assignees: Option<Vec<String>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub remove_assignees: Option<Vec<String>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub add_labels: Option<Vec<String>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub remove_labels: Option<Vec<String>>,
        /// Values by custom field key; `null` clears one.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub custom_fields: Option<BTreeMap<String, Value>>,
    }

    pub struct NewStatus {
        pub category: Category,
        pub name: String,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub color: Option<String>,
    }

    pub struct StatusPatch {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub name: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub color: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub is_default: Option<bool>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub archived: Option<bool>,
    }

    pub struct NewTicketType {
        pub name: String,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub icon: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub color: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub template: Option<String>,
    }

    pub struct TicketTypePatch {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub name: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub icon: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub color: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub template: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub archived: Option<bool>,
    }

    pub struct NewSelectOption {
        pub name: String,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub color: Option<String>,
    }

    pub struct NewCustomField {
        pub key: String,
        pub name: String,
        pub field_type: FieldType,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub options: Option<Vec<NewSelectOption>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub type_ids: Option<Vec<String>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub required_for_ready: Option<bool>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub show_on_card: Option<bool>,
    }

    pub struct CustomFieldPatch {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub name: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub field_type: Option<FieldType>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub add_options: Option<Vec<NewSelectOption>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub rename_options: Option<Vec<SelectOption>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub type_ids: Option<Vec<String>>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub required_for_ready: Option<bool>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub show_on_card: Option<bool>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub archived: Option<bool>,
    }

    pub struct NewLabel {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub project: Option<String>,
        pub name: String,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub color: Option<String>,
    }

    pub struct LabelPatch {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub name: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub color: Option<String>,
    }

    pub struct SettingsPatch {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub dor: Option<DorSettings>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub stale_ticket_days: Option<u32>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub stale_project_days: Option<u32>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub capture_shortcut: Option<String>,
    }

    pub struct PreferencesPatch {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub theme: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub language: Option<String>,
    }

    /// The portable global configuration, `waypoint.config.json`.
    pub struct ConfigFile {
        #[serde(rename = "schemaVersion")]
        pub schema_version: u32,
        pub statuses: Vec<Status>,
        pub types: Vec<TicketType>,
        pub custom_fields: Vec<CustomField>,
        pub labels: Vec<Label>,
        pub settings: Settings,
    }

    /// The answer of a capture typed in the quick capture window or sent by the MCP.
    pub struct CaptureInput {
        pub title: String,
        /// Key of a project; `#KEY` in the title works too.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub project: Option<String>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub note: Option<String>,
    }

    pub struct MoveTicket {
        pub key: String,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub status: Option<String>,
        /// Key of the ticket the moved one lands after, `None` for the top.
        #[serde(default, deserialize_with = "patch")]
        #[schemars(transform = no_default)]
        #[cfg_attr(test, ts(optional))]
        pub after: Option<Option<String>>,
        /// Key of the ticket the moved one lands before, `None` for the bottom.
        #[serde(default, deserialize_with = "patch")]
        #[schemars(transform = no_default)]
        #[cfg_attr(test, ts(optional))]
        pub before: Option<Option<String>>,
        /// Accept a ready status even when the DoR is not met; humans only, traced in the activity.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub force: Option<bool>,
        /// Why the ticket is cancelled, required with a cancelled status and recorded as a comment.
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        pub reason: Option<String>,
    }

    pub struct ActivityEvent {
        pub id: i64,
        pub entity_type: String,
        pub entity_id: String,
        pub ticket_id: Option<String>,
        pub project_id: Option<String>,
        pub kind: String,
    }

    pub struct DailyHeat {
        pub project_id: String,
        pub counts: Vec<u32>,
    }

    pub struct BackupInfo {
        pub path: String,
        pub created_at: String,
        pub size_bytes: u64,
    }

    pub struct ExportResult {
        pub directory: String,
        pub files: u32,
    }
}

impl Default for DorSettings {
    fn default() -> Self {
        DorSettings {
            description: true,
            acceptance_criterion: true,
            repository: true,
            milestone: false,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            dor: DorSettings::default(),
            stale_ticket_days: 7,
            stale_project_days: 14,
            capture_shortcut: "CommandOrControl+Shift+Up".into(),
        }
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences {
            theme: "system".into(),
            language: "system".into(),
        }
    }
}

impl CategoryCounts {
    pub fn add(&mut self, category: Category, count: u32) {
        let slot = match category {
            Category::Triage => &mut self.triage,
            Category::Draft => &mut self.draft,
            Category::Ready => &mut self.ready,
            Category::InProgress => &mut self.in_progress,
            Category::Done => &mut self.done,
            Category::Cancelled => &mut self.cancelled,
        };
        *slot += count;
    }

    pub fn open(&self) -> u32 {
        self.triage + self.draft + self.ready + self.in_progress
    }
}

impl From<&Actor> for ActorRef {
    fn from(actor: &Actor) -> Self {
        ActorRef {
            id: actor.id.clone(),
            kind: actor.kind,
            handle: actor.handle.clone(),
            display_name: actor.display_name.clone(),
        }
    }
}

#[cfg(test)]
mod typescript;
