// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the tools answer: tickets, projects and milestones by name and key, never by internal id.

use std::collections::{BTreeMap, HashMap};

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;
use waypoint_api::{
    Actor, ActorKind, Category, CategoryCounts, ChecklistKind, Configuration, DorReport, DorRule, Link, LinkKind,
    Milestone, MilestoneState, Overview, Priority, Progress, Project, Repository, Ticket, TicketRef, TicketSummary,
    WatchItem,
};
use waypoint_core::{Result, Workspace};

/// How many comments `get_ticket` returns, newest last.
const RECENT_COMMENTS: usize = 20;

#[derive(Debug, Serialize, JsonSchema)]
pub struct TicketLine {
    pub key: String,
    pub title: String,
    pub project: Option<String>,
    pub r#type: String,
    pub status: String,
    pub category: Category,
    pub priority: Priority,
    pub milestone: Option<String>,
    /// Handles of the assigned actors.
    pub assignees: Vec<String>,
    pub labels: Vec<String>,
    pub is_blocked: bool,
    /// False when the ticket does not meet the Definition of Ready (only meaningful for ready tickets).
    pub is_dor_met: bool,
    pub criteria_done: u32,
    pub criteria_total: u32,
    pub subtasks_done: u32,
    pub subtasks_total: u32,
    pub updated_at: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ChecklistLine {
    /// Pass it to `set_checklist_item`.
    pub id: String,
    pub text: String,
    pub checked: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CommentLine {
    pub author: String,
    pub author_kind: ActorKind,
    pub body: String,
    pub created_at: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RepositoryView {
    pub name: String,
    pub remote_url: String,
    /// The checkout on this machine, when known.
    pub local_path: Option<String>,
    pub default_branch: String,
}

impl From<Repository> for RepositoryView {
    fn from(r: Repository) -> Self {
        RepositoryView {
            name: r.name,
            remote_url: r.remote_url,
            local_path: r.local_path,
            default_branch: r.default_branch,
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LinkView {
    pub kind: LinkKind,
    pub url: String,
    pub title: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct WatchView {
    /// `stale_ticket`, `blocked_ticket`, `stale_project` or `late_milestone`.
    pub kind: String,
    pub project_key: Option<String>,
    pub ticket_key: Option<String>,
    /// The name of the late milestone.
    pub milestone: Option<String>,
    pub title: String,
    pub days: u32,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TicketView {
    pub key: String,
    pub title: String,
    pub description: String,
    pub project: Option<String>,
    pub r#type: String,
    pub status: String,
    pub category: Category,
    pub priority: Priority,
    pub milestone: Option<String>,
    /// The target repository, with its remote and, when known, its local checkout.
    pub repository: Option<RepositoryView>,
    pub assignees: Vec<String>,
    pub labels: Vec<String>,
    /// True when blocked by hand or by a dependency that is neither done nor cancelled.
    pub is_blocked: bool,
    pub blocked_manual: bool,
    pub blocked_reason: Option<String>,
    pub depends_on: Vec<TicketRef>,
    pub blocks: Vec<TicketRef>,
    pub acceptance_criteria: Vec<ChecklistLine>,
    pub subtasks: Vec<ChecklistLine>,
    pub links: Vec<LinkView>,
    /// Values by field key: option names for selects, actor handles for actor fields.
    pub custom_fields: BTreeMap<String, Value>,
    /// The Definition of Ready, rule by rule.
    pub dor: DorReport,
    /// The most recent comments, oldest first.
    pub comments: Vec<CommentLine>,
    pub comment_count: u32,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    /// True when a person deleted the ticket: it waits in the trash and is no live work.
    pub is_in_trash: bool,
    /// Former keys that still lead to this ticket.
    pub aliases: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct MilestoneView {
    pub id: String,
    pub project: String,
    pub name: String,
    pub goal: String,
    pub start_date: Option<String>,
    pub target_date: Option<String>,
    pub state: MilestoneState,
    pub progress: Progress,
    pub is_late: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ProjectView {
    pub key: String,
    pub name: String,
    pub description: String,
    pub repositories: Vec<RepositoryView>,
    /// Tickets per category, deleted ones left out.
    pub counts: CategoryCounts,
    pub last_activity_at: Option<String>,
    pub is_stale: bool,
    pub is_archived: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct OverviewProjectView {
    pub project: ProjectView,
    pub active_milestone: Option<MilestoneView>,
    /// The ready ticket to take first in this project.
    pub next_ready: Option<TicketLine>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct OverviewView {
    pub projects: Vec<OverviewProjectView>,
    /// Ready and unblocked tickets of every project, most urgent first.
    pub ready: Vec<TicketLine>,
    pub in_progress: Vec<TicketLine>,
    /// Stagnant tickets and projects, blocked tickets, late milestones.
    pub watch: Vec<WatchView>,
    /// Tickets waiting in triage.
    pub inbox_count: u32,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CreatedTicket {
    pub key: String,
    pub title: String,
    pub status: String,
    pub category: Category,
    pub depends_on: Vec<String>,
    pub is_dor_met: bool,
    /// The DoR rules still missing before the ticket can be ready.
    pub missing_rules: Vec<DorRule>,
}

/// Names by id, read once per call.
/// A label by the key of its project, which a ticket of that project alone may carry.
#[derive(Debug, Serialize, JsonSchema)]
pub struct LabelView {
    pub name: String,
    pub color: String,
    /// Key of the project the label belongs to; `None` for a label every project shares.
    pub project: Option<String>,
}

/// The configuration, its labels named by project key.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ConfigurationView {
    pub statuses: Vec<waypoint_api::Status>,
    pub types: Vec<waypoint_api::TicketType>,
    pub custom_fields: Vec<waypoint_api::CustomField>,
    pub labels: Vec<LabelView>,
    pub settings: waypoint_api::Settings,
    pub limits: waypoint_api::Limits,
    /// The DoR rules that apply now, in order.
    pub active_dor_rules: Vec<DorRule>,
}

pub struct Names {
    config: Configuration,
    actors: Vec<Actor>,
    milestones: HashMap<String, String>,
    projects: HashMap<String, String>,
}

impl Names {
    pub fn load(ws: &Workspace) -> Result<Self> {
        // The rows alone, in one read: the read models of projects and milestones compute their counts
        // and progress over every ticket, and every answer loads these names. The rows also keep the
        // milestones of archived projects, whose tickets an agent still reads.
        let mut projects = HashMap::new();
        let mut milestones = HashMap::new();
        ws.store().read(&mut |tx| {
            projects = tx.projects()?.into_iter().map(|p| (p.id, p.key)).collect();
            milestones = tx.milestones(None)?.into_iter().map(|m| (m.id, m.name)).collect();
            Ok(())
        })?;
        Ok(Names {
            config: ws.configuration()?,
            actors: ws.actors()?,
            milestones,
            projects,
        })
    }

    fn status(&self, id: &str) -> String {
        self.config
            .statuses
            .iter()
            .find(|s| s.id == id)
            .map_or_else(|| id.to_owned(), |s| s.name.clone())
    }

    fn kind(&self, id: &str) -> String {
        self.config
            .types
            .iter()
            .find(|t| t.id == id)
            .map_or_else(|| id.to_owned(), |t| t.name.clone())
    }

    fn label(&self, id: &str) -> String {
        self.config
            .labels
            .iter()
            .find(|l| l.id == id)
            .map_or_else(|| id.to_owned(), |l| l.name.clone())
    }

    fn milestone(&self, id: Option<&str>) -> Option<String> {
        id.map(|id| self.milestones.get(id).cloned().unwrap_or_else(|| id.to_owned()))
    }

    pub fn line(&self, t: &TicketSummary) -> TicketLine {
        TicketLine {
            key: t.key.clone(),
            title: t.title.clone(),
            project: t.project_key.clone(),
            r#type: self.kind(&t.type_id),
            status: self.status(&t.status_id),
            category: t.category,
            priority: t.priority,
            milestone: self.milestone(t.milestone_id.as_deref()),
            assignees: t.assignees.iter().map(|a| a.handle.clone()).collect(),
            labels: t.label_ids.iter().map(|id| self.label(id)).collect(),
            is_blocked: t.is_blocked,
            is_dor_met: t.is_dor_met,
            criteria_done: t.criteria_done,
            criteria_total: t.criteria_total,
            subtasks_done: t.subtasks_done,
            subtasks_total: t.subtasks_total,
            updated_at: t.updated_at.clone(),
        }
    }

    pub fn ticket(&self, t: Ticket) -> TicketView {
        let lines = |kind: ChecklistKind| -> Vec<ChecklistLine> {
            t.checklist
                .iter()
                .filter(|i| i.kind == kind)
                .map(|i| ChecklistLine {
                    id: i.id.clone(),
                    text: i.text.clone(),
                    checked: i.checked,
                })
                .collect()
        };
        let comment_count = t.comments.len() as u32;
        let skip = t.comments.len().saturating_sub(RECENT_COMMENTS);
        TicketView {
            acceptance_criteria: lines(ChecklistKind::Criterion),
            subtasks: lines(ChecklistKind::Subtask),
            custom_fields: waypoint_export::readable::field_values(
                &self.config.custom_fields,
                &t.custom_fields,
                &self.actors,
            ),
            r#type: self.kind(&t.type_id),
            status: self.status(&t.status_id),
            milestone: self.milestone(t.milestone_id.as_deref()),
            assignees: t.assignees.iter().map(|a| a.handle.clone()).collect(),
            labels: t.labels.iter().map(|l| l.name.clone()).collect(),
            comments: t
                .comments
                .into_iter()
                .skip(skip)
                .map(|c| CommentLine {
                    author: c.author.handle,
                    author_kind: c.author.kind,
                    body: c.body,
                    created_at: c.created_at,
                })
                .collect(),
            comment_count,
            created_by: t.created_by.handle,
            key: t.key,
            title: t.title,
            description: t.description,
            project: t.project_key,
            category: t.category,
            priority: t.priority,
            repository: t.repository.map(RepositoryView::from),
            is_blocked: t.is_blocked,
            blocked_manual: t.blocked_manual,
            blocked_reason: t.blocked_reason,
            depends_on: t.depends_on,
            blocks: t.blocks,
            links: t
                .links
                .into_iter()
                .map(|l: Link| LinkView {
                    kind: l.kind,
                    url: l.url,
                    title: l.title,
                })
                .collect(),
            dor: t.dor,
            created_at: t.created_at,
            updated_at: t.updated_at,
            started_at: t.started_at,
            completed_at: t.completed_at,
            is_in_trash: t.deleted_at.is_some(),
            aliases: t.aliases,
        }
    }

    pub fn created(&self, t: &Ticket) -> CreatedTicket {
        CreatedTicket {
            key: t.key.clone(),
            title: t.title.clone(),
            status: self.status(&t.status_id),
            category: t.category,
            depends_on: t.depends_on.iter().map(|d| d.key.clone()).collect(),
            is_dor_met: t.dor.is_met,
            missing_rules: t.dor.checks.iter().filter(|c| !c.is_met).map(|c| c.rule).collect(),
        }
    }

    pub fn configuration(&self) -> ConfigurationView {
        let config = self.config.clone();
        ConfigurationView {
            labels: config
                .labels
                .into_iter()
                .map(|label| LabelView {
                    project: label.project_id.and_then(|id| self.projects.get(&id).cloned()),
                    name: label.name,
                    color: label.color,
                })
                .collect(),
            statuses: config.statuses,
            types: config.types,
            custom_fields: config.custom_fields,
            settings: config.settings,
            limits: config.limits,
            active_dor_rules: config.active_dor_rules,
        }
    }

    pub fn project(&self, p: Project) -> ProjectView {
        ProjectView {
            key: p.key,
            name: p.name,
            description: p.description,
            repositories: p.repositories.into_iter().map(RepositoryView::from).collect(),
            counts: p.counts,
            last_activity_at: p.last_activity_at,
            is_stale: p.is_stale,
            is_archived: p.archived_at.is_some(),
        }
    }

    pub fn milestone_view(&self, m: Milestone) -> MilestoneView {
        MilestoneView {
            project: if m.project_key.is_empty() {
                self.projects.get(&m.project_id).cloned().unwrap_or_default()
            } else {
                m.project_key
            },
            id: m.id,
            name: m.name,
            goal: m.goal,
            start_date: m.start_date,
            target_date: m.target_date,
            state: m.state,
            progress: m.progress,
            is_late: m.is_late,
        }
    }

    fn watch(&self, w: WatchItem) -> WatchView {
        WatchView {
            milestone: self.milestone(w.milestone_id.as_deref()),
            kind: w.kind,
            project_key: w.project_key,
            ticket_key: w.ticket_key,
            title: w.title,
            days: w.days,
        }
    }

    pub fn overview(&self, o: Overview) -> OverviewView {
        OverviewView {
            projects: o
                .projects
                .into_iter()
                .map(|p| OverviewProjectView {
                    project: self.project(p.project),
                    active_milestone: p.active_milestone.map(|m| self.milestone_view(m)),
                    next_ready: p.next_ready.as_ref().map(|t| self.line(t)),
                })
                .collect(),
            ready: o.ready.iter().map(|t| self.line(t)).collect(),
            in_progress: o.in_progress.iter().map(|t| self.line(t)).collect(),
            watch: o.watch.into_iter().map(|w| self.watch(w)).collect(),
            inbox_count: o.inbox_count,
        }
    }
}
