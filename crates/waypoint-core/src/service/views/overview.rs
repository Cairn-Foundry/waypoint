// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The overview: where every project stands and what needs attention.

use std::collections::{HashMap, HashSet};

use chrono::{Duration, Utc};
use waypoint_api::{Category, Milestone, MilestoneState, Overview, OverviewProject, WatchItem};

use super::{HEAT_DAYS, ProjectContext};
use crate::rules::{days_since, ticket_key};
use crate::store::{ProjectRow, TicketListRow, TicketQuery};
use crate::{Loaded, Result, Workspace};

impl Workspace {
    /// The home screen: where every project stands and what is ready to take.
    pub fn overview(&self) -> Result<Overview> {
        self.read(|tx| {
            let loaded = Loaded::load(tx)?;
            let context = ProjectContext::load(tx)?;
            let projects = tx.projects()?;
            let live: Vec<ProjectRow> = projects.iter().filter(|p| p.archived_at.is_none()).cloned().collect();
            let live_ids: HashSet<&str> = live.iter().map(|p| p.id.as_str()).collect();
            let now = self.now_time();

            let open = tx.list_tickets(&TicketQuery {
                categories: vec![Category::Triage, Category::Ready, Category::InProgress],
                ..Default::default()
            })?;
            let inbox_count = open.iter().filter(|r| r.category == Category::Triage).count() as u32;
            let in_live = |row: &TicketListRow| row.ticket.project_id.as_deref().is_some_and(|p| live_ids.contains(p));
            let mut ready_rows: Vec<TicketListRow> = open
                .iter()
                .filter(|r| {
                    r.category == Category::Ready && in_live(r) && !r.ticket.blocked_manual && r.open_dependencies == 0
                })
                .cloned()
                .collect();
            ready_rows.sort_by(|a, b| {
                b.ticket
                    .priority
                    .rank()
                    .cmp(&a.ticket.priority.rank())
                    .then_with(|| a.ticket.position.cmp(&b.ticket.position))
            });
            let progress_rows: Vec<TicketListRow> = open
                .iter()
                .filter(|r| r.category == Category::InProgress && in_live(r))
                .cloned()
                .collect();
            let blocked_rows: Vec<&TicketListRow> = open
                .iter()
                .filter(|r| {
                    matches!(r.category, Category::Ready | Category::InProgress)
                        && in_live(r)
                        && (r.ticket.blocked_manual || r.open_dependencies > 0)
                })
                .collect();

            let ready = self.summaries(tx, &loaded, ready_rows.iter().take(200).cloned().collect())?;
            let in_progress = self.summaries(tx, &loaded, progress_rows.clone())?;

            let since = (now - Duration::days(HEAT_DAYS - 1)).format("%Y-%m-%d").to_string();
            let mut heat: HashMap<String, Vec<u32>> = HashMap::new();
            let start =
                chrono::NaiveDate::parse_from_str(&since, "%Y-%m-%d").unwrap_or_else(|_| Utc::now().date_naive());
            for (project_id, day, count) in tx.activity_per_day(&since)? {
                if let Ok(day) = chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d") {
                    let index = (day - start).num_days();
                    if (0..HEAT_DAYS).contains(&index) {
                        heat.entry(project_id).or_insert_with(|| vec![0; HEAT_DAYS as usize])[index as usize] += count;
                    }
                }
            }

            let all_milestones: Vec<Milestone> = tx
                .milestones(None)?
                .into_iter()
                .filter(|m| m.archived_at.is_none() && live_ids.contains(m.project_id.as_str()))
                .map(|m| self.build_milestone(&context, &projects, m))
                .collect();

            let mut sorted_live = live.clone();
            sorted_live.sort_by(|a, b| {
                b.is_favorite
                    .cmp(&a.is_favorite)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            let mut overview_projects = Vec::new();
            let mut watch = Vec::new();
            for row in sorted_live {
                let mut mine: Vec<&Milestone> = all_milestones.iter().filter(|m| m.project_id == row.id).collect();
                mine.sort_by(|a, b| a.position.cmp(&b.position));
                let active = mine
                    .iter()
                    .find(|m| m.state == MilestoneState::Active)
                    .or_else(|| mine.iter().find(|m| m.state == MilestoneState::Planned))
                    .map(|m| (*m).clone());
                let next_ready = ready
                    .iter()
                    .find(|t| t.project_id.as_deref() == Some(row.id.as_str()))
                    .cloned();
                let project = self.build_project(&context, &loaded, row.clone());
                if project.is_stale {
                    let since = project.last_activity_at.as_deref().unwrap_or(&project.created_at);
                    watch.push(WatchItem {
                        kind: "stale_project".into(),
                        project_key: Some(project.key.clone()),
                        ticket_key: None,
                        milestone_id: None,
                        title: project.name.clone(),
                        days: days_since(since, now),
                    });
                }
                overview_projects.push(OverviewProject {
                    heat: heat.remove(&row.id).unwrap_or_else(|| vec![0; HEAT_DAYS as usize]),
                    project,
                    active_milestone: active,
                    next_ready,
                });
            }
            for ticket in in_progress.iter().filter(|t| t.is_stale) {
                watch.push(WatchItem {
                    kind: "stale_ticket".into(),
                    project_key: ticket.project_key.clone(),
                    ticket_key: Some(ticket.key.clone()),
                    milestone_id: None,
                    title: ticket.title.clone(),
                    days: days_since(&ticket.status_changed_at, now),
                });
            }
            for row in blocked_rows {
                watch.push(WatchItem {
                    kind: "blocked_ticket".into(),
                    project_key: row.project_key.clone(),
                    ticket_key: Some(ticket_key(row.project_key.as_deref(), row.ticket.number)),
                    milestone_id: None,
                    title: row.ticket.title.clone(),
                    days: days_since(&row.ticket.updated_at, now),
                });
            }
            for milestone in all_milestones.iter().filter(|m| m.is_late) {
                let target = milestone.target_date.clone().unwrap_or_default();
                let days = chrono::NaiveDate::parse_from_str(&target, "%Y-%m-%d")
                    .map_or(0, |d| (now.date_naive() - d).num_days().max(0) as u32);
                watch.push(WatchItem {
                    kind: "late_milestone".into(),
                    project_key: Some(milestone.project_key.clone()),
                    ticket_key: None,
                    milestone_id: Some(milestone.id.clone()),
                    title: milestone.name.clone(),
                    days,
                });
            }
            Ok(Overview {
                projects: overview_projects,
                ready,
                in_progress,
                watch,
                inbox_count,
                milestones: all_milestones,
            })
        })
    }
}
