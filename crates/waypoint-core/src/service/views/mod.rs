// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Read models: projects, milestones, ticket lists and details, the global overview, the activity.

use std::collections::{HashMap, HashSet};

use serde_json::Value;
use waypoint_api::{CategoryCounts, Milestone, MilestoneState, Progress, Project, Repository, TicketSummary};

use crate::rules::{DorInput, days_since, evaluate_dor, is_ticket_stale, ticket_key};
use crate::store::{MilestoneRow, ProjectRow, TicketListRow, Tx};
use crate::{Loaded, Result, Workspace, actor_ref};

mod activity;
mod overview;
mod projects;
mod tickets;

const DEFAULT_PAGE: u32 = 100;
const MAX_PAGE: u32 = 1000;
const HEAT_DAYS: i64 = 14;

/// What the project and milestone views share, read once.
struct ProjectContext {
    counts: HashMap<Option<String>, CategoryCounts>,
    last_activity: HashMap<String, String>,
    repositories: Vec<Repository>,
    progress: HashMap<String, (u32, u32)>,
}

impl ProjectContext {
    fn load(tx: &dyn Tx) -> Result<Self> {
        let mut counts: HashMap<Option<String>, CategoryCounts> = HashMap::new();
        for (project_id, category, count) in tx.category_counts()? {
            counts.entry(project_id).or_default().add(category, count);
        }
        Ok(ProjectContext {
            counts,
            last_activity: tx.last_activity()?.into_iter().collect(),
            repositories: tx.repositories()?,
            progress: tx
                .milestone_progress()?
                .into_iter()
                .map(|(id, done, total)| (id, (done, total)))
                .collect(),
        })
    }
}

impl Workspace {
    fn build_project(&self, context: &ProjectContext, loaded: &Loaded, row: ProjectRow) -> Project {
        let counts = context.counts.get(&Some(row.id.clone())).cloned().unwrap_or_default();
        let last_activity_at = context.last_activity.get(&row.id).cloned();
        let since = last_activity_at.as_deref().unwrap_or(&row.created_at);
        let is_stale = row.archived_at.is_none()
            && counts.open() > 0
            && days_since(since, self.now_time()) >= loaded.settings.stale_project_days;
        Project {
            repositories: context
                .repositories
                .iter()
                .filter(|r| r.project_id == row.id)
                .cloned()
                .collect(),
            id: row.id,
            key: row.key,
            name: row.name,
            description: row.description,
            color: row.color,
            icon: row.icon,
            default_type_id: row.default_type_id,
            is_favorite: row.is_favorite,
            archived_at: row.archived_at,
            created_at: row.created_at,
            counts,
            last_activity_at,
            is_stale,
        }
    }

    fn build_milestone(&self, context: &ProjectContext, projects: &[ProjectRow], row: MilestoneRow) -> Milestone {
        let (done, total) = context.progress.get(&row.id).copied().unwrap_or((0, 0));
        let today = self.now_time().format("%Y-%m-%d").to_string();
        let is_late = row.archived_at.is_none()
            && matches!(row.state, MilestoneState::Planned | MilestoneState::Active)
            && row.target_date.as_deref().is_some_and(|target| target < today.as_str())
            && (total == 0 || done < total);
        Milestone {
            project_key: projects
                .iter()
                .find(|p| p.id == row.project_id)
                .map(|p| p.key.clone())
                .unwrap_or_default(),
            id: row.id,
            project_id: row.project_id,
            name: row.name,
            goal: row.goal,
            start_date: row.start_date,
            target_date: row.target_date,
            state: row.state,
            position: row.position,
            archived_at: row.archived_at,
            progress: Progress { done, total },
            is_late,
        }
    }

    fn summaries(&self, tx: &dyn Tx, loaded: &Loaded, rows: Vec<TicketListRow>) -> Result<Vec<TicketSummary>> {
        let repositories = tx.repositories()?;
        let with_repositories: HashSet<&str> = repositories.iter().map(|r| r.project_id.as_str()).collect();
        let ids: Vec<String> = rows.iter().map(|r| r.ticket.id.clone()).collect();
        let mut values: HashMap<String, HashMap<String, Value>> = HashMap::new();
        for (ticket_id, field_id, value) in tx.field_values_of(&ids)? {
            values.entry(ticket_id).or_default().insert(field_id, value);
        }
        let on_card: Vec<_> = loaded
            .fields
            .iter()
            .filter(|f| f.show_on_card && f.archived_at.is_none())
            .collect();
        let empty = HashMap::new();
        let now = self.now_time();
        Ok(rows
            .into_iter()
            .map(|row| {
                let ticket = row.ticket;
                let values = values.get(&ticket.id).unwrap_or(&empty);
                let report = evaluate_dor(
                    &DorInput {
                        has_project: ticket.project_id.is_some(),
                        description: &ticket.description,
                        template: loaded
                            .types
                            .iter()
                            .find(|t| t.id == ticket.type_id)
                            .map_or("", |t| t.template.as_str()),
                        criteria: row.criteria_total,
                        project_has_repositories: ticket
                            .project_id
                            .as_deref()
                            .is_some_and(|p| with_repositories.contains(p)),
                        has_repository: ticket.repository_id.is_some(),
                        has_milestone: ticket.milestone_id.is_some(),
                        type_id: &ticket.type_id,
                        values,
                    },
                    &loaded.settings.dor,
                    &loaded.fields,
                );
                let card_fields = on_card
                    .iter()
                    .filter_map(|field| values.get(&field.id).map(|value| (field.key.clone(), value.clone())))
                    .collect();
                TicketSummary {
                    key: ticket_key(row.project_key.as_deref(), ticket.number),
                    project_key: row.project_key,
                    category: row.category,
                    assignees: row
                        .assignee_ids
                        .iter()
                        .map(|id| actor_ref(&loaded.actors, id))
                        .collect(),
                    label_ids: row.label_ids,
                    is_blocked: ticket.blocked_manual || row.open_dependencies > 0,
                    is_stale: is_ticket_stale(
                        row.category,
                        &ticket.status_changed_at,
                        now,
                        loaded.settings.stale_ticket_days,
                    ),
                    is_dor_met: report.is_met,
                    criteria_done: row.criteria_done,
                    criteria_total: row.criteria_total,
                    subtasks_done: row.subtasks_done,
                    subtasks_total: row.subtasks_total,
                    card_fields,
                    id: ticket.id,
                    title: ticket.title,
                    project_id: ticket.project_id,
                    type_id: ticket.type_id,
                    status_id: ticket.status_id,
                    priority: ticket.priority,
                    milestone_id: ticket.milestone_id,
                    repository_id: ticket.repository_id,
                    position: ticket.position,
                    created_at: ticket.created_at,
                    updated_at: ticket.updated_at,
                    status_changed_at: ticket.status_changed_at,
                }
            })
            .collect())
    }
}
