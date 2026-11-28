// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Read models: projects, milestones, ticket lists and details, the global overview, the activity.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Duration, Utc};
use serde_json::Value;
use waypoint_api::{
    Activity, ActivityEvent, ActorActivity, Category, CategoryCounts, Comment, Milestone, MilestoneState, Overview,
    OverviewProject, Page, Progress, Project, ProjectDetail, Repository, Ticket, TicketFilter, TicketRef,
    TicketSummary, WatchItem,
};

use super::tickets::{dor_for, key_of, open_dependencies};
use super::{find_project, find_ticket, find_ticket_any};
use crate::rules::{DorInput, days_since, evaluate_dor, is_ticket_stale, ticket_key};
use crate::store::{ActivityRow, MilestoneRow, ProjectRow, TicketListRow, TicketQuery, Tx};
use crate::{Error, Loaded, Result, Workspace, actor_ref};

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

    pub(crate) fn project_view(&self, id: &str) -> Result<Project> {
        self.read(|tx| {
            let loaded = Loaded::load(tx)?;
            let row = find_project(tx, id)?;
            Ok(self.build_project(&ProjectContext::load(tx)?, &loaded, row))
        })
    }

    /// Projects, favorites first then by name; archived ones only on request.
    pub fn list_projects(&self, include_archived: bool) -> Result<Vec<Project>> {
        self.read(|tx| {
            let loaded = Loaded::load(tx)?;
            let context = ProjectContext::load(tx)?;
            let mut rows: Vec<ProjectRow> = tx
                .projects()?
                .into_iter()
                .filter(|p| include_archived || p.archived_at.is_none())
                .collect();
            rows.sort_by(|a, b| {
                b.is_favorite
                    .cmp(&a.is_favorite)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            Ok(rows
                .into_iter()
                .map(|row| self.build_project(&context, &loaded, row))
                .collect())
        })
    }

    pub fn get_project(&self, key: &str) -> Result<ProjectDetail> {
        self.read(|tx| {
            let loaded = Loaded::load(tx)?;
            let context = ProjectContext::load(tx)?;
            let projects = tx.projects()?;
            let row = find_project(tx, key)?;
            let mut milestones: Vec<Milestone> = tx
                .milestones(Some(&row.id))?
                .into_iter()
                .map(|m| self.build_milestone(&context, &projects, m))
                .collect();
            milestones.sort_by(|a, b| a.position.cmp(&b.position));
            let labels = loaded
                .labels
                .iter()
                .filter(|l| l.project_id.is_none() || l.project_id.as_deref() == Some(row.id.as_str()))
                .cloned()
                .collect();
            Ok(ProjectDetail {
                project: self.build_project(&context, &loaded, row),
                milestones,
                labels,
            })
        })
    }

    pub(crate) fn milestone_view(&self, id: &str) -> Result<Milestone> {
        self.read(|tx| {
            let row = tx
                .milestones(None)?
                .into_iter()
                .find(|m| m.id == id)
                .ok_or_else(|| Error::not_found(format!("milestone `{id}`")))?;
            Ok(self.build_milestone(&ProjectContext::load(tx)?, &tx.projects()?, row))
        })
    }

    /// Milestones of one project or of all, in their order; archived ones and those of archived projects left out.
    pub fn list_milestones(&self, project: Option<&str>) -> Result<Vec<Milestone>> {
        self.read(|tx| {
            let projects = tx.projects()?;
            let project_id = match project {
                Some(key) => Some(find_project(tx, key)?.id),
                None => None,
            };
            let live: HashSet<&str> = projects
                .iter()
                .filter(|p| p.archived_at.is_none())
                .map(|p| p.id.as_str())
                .collect();
            let context = ProjectContext::load(tx)?;
            let mut milestones: Vec<Milestone> = tx
                .milestones(project_id.as_deref())?
                .into_iter()
                .filter(|m| m.archived_at.is_none() && (project_id.is_some() || live.contains(m.project_id.as_str())))
                .map(|m| self.build_milestone(&context, &projects, m))
                .collect();
            milestones.sort_by(|a, b| {
                a.project_key
                    .cmp(&b.project_key)
                    .then_with(|| a.position.cmp(&b.position))
            });
            Ok(milestones)
        })
    }

    pub fn get_ticket(&self, key: &str) -> Result<Ticket> {
        let id = self.read(|tx| Ok(find_ticket_any(tx, key)?.id))?;
        self.ticket_view(&id)
    }

    pub(crate) fn ticket_view(&self, id: &str) -> Result<Ticket> {
        self.read(|tx| {
            let loaded = Loaded::load(tx)?;
            let row = tx
                .ticket(id)?
                .ok_or_else(|| Error::not_found(format!("ticket `{id}`")))?;
            let key = key_of(tx, &row)?;
            let project_key = match &row.project_id {
                Some(project_id) => Some(find_project(tx, project_id)?.key),
                None => None,
            };
            let category = loaded.category_of(&row.status_id);
            let open = open_dependencies(tx, &loaded, &row.id)?;
            let reference = |tx: &dyn Tx, id: &str| -> Result<Option<TicketRef>> {
                Ok(match tx.ticket(id)? {
                    Some(t) if t.deleted_at.is_none() => Some(TicketRef {
                        key: key_of(tx, &t)?,
                        title: t.title.clone(),
                        category: loaded.category_of(&t.status_id),
                    }),
                    _ => None,
                })
            };
            let mut depends_on = Vec::new();
            for dependency in tx.dependencies(&row.id)? {
                depends_on.extend(reference(tx, &dependency)?);
            }
            let mut blocks = Vec::new();
            for dependent in tx.dependents(&row.id)? {
                blocks.extend(reference(tx, &dependent)?);
            }
            let label_ids = tx.ticket_labels(&row.id)?;
            let mut checklist = tx.checklist(&row.id)?;
            checklist.sort_by(|a, b| a.position.cmp(&b.position));
            let custom_fields: BTreeMap<String, Value> = tx
                .field_values(&row.id)?
                .into_iter()
                .filter_map(|(field_id, value)| {
                    loaded
                        .fields
                        .iter()
                        .find(|f| f.id == field_id)
                        .map(|f| (f.key.clone(), value))
                })
                .collect();
            let comments = tx
                .comments(&row.id)?
                .into_iter()
                .map(|c| Comment {
                    id: c.id,
                    author: actor_ref(&loaded.actors, &c.author_id),
                    body: c.body,
                    created_at: c.created_at,
                    edited_at: c.edited_at,
                })
                .collect();
            let repository = match &row.repository_id {
                Some(id) => tx.repositories()?.into_iter().find(|r| r.id == *id),
                None => None,
            };
            Ok(Ticket {
                dor: dor_for(tx, &loaded, &row)?,
                key,
                project_key,
                category,
                is_blocked: row.blocked_manual || !open.is_empty(),
                is_stale: is_ticket_stale(
                    category,
                    &row.status_changed_at,
                    self.now_time(),
                    loaded.settings.stale_ticket_days,
                ),
                created_by: actor_ref(&loaded.actors, &row.created_by),
                assignees: tx
                    .assignees(&row.id)?
                    .iter()
                    .map(|id| actor_ref(&loaded.actors, id))
                    .collect(),
                labels: loaded
                    .labels
                    .iter()
                    .filter(|l| label_ids.contains(&l.id))
                    .cloned()
                    .collect(),
                checklist,
                depends_on,
                blocks,
                links: tx.links(&row.id)?,
                custom_fields,
                comments,
                aliases: tx.aliases(&row.id)?,
                repository,
                id: row.id,
                title: row.title,
                description: row.description,
                project_id: row.project_id,
                type_id: row.type_id,
                status_id: row.status_id,
                priority: row.priority,
                milestone_id: row.milestone_id,
                blocked_manual: row.blocked_manual,
                blocked_reason: row.blocked_reason,
                position: row.position,
                created_at: row.created_at,
                updated_at: row.updated_at,
                status_changed_at: row.status_changed_at,
                started_at: row.started_at,
                completed_at: row.completed_at,
                deleted_at: row.deleted_at,
            })
        })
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

    /// Resolves the names of a filter to ids; an unknown name is a validation error, not an empty list.
    fn query_of(tx: &dyn Tx, loaded: &Loaded, filter: &TicketFilter) -> Result<TicketQuery> {
        let project = match filter.project.as_deref() {
            Some(key) => Some(find_project(tx, key)?),
            None => None,
        };
        let project_id = project.as_ref().map(|p| p.id.clone());
        let milestone_id = match (filter.milestone.as_deref(), &project_id) {
            (Some(wanted), Some(project_id)) => Some(super::milestones::resolve_milestone(tx, project_id, wanted)?.id),
            (Some(wanted), None) => Some(
                tx.milestones(None)?
                    .into_iter()
                    .find(|m| m.id == wanted)
                    .map(|m| m.id)
                    .ok_or_else(|| Error::invalid("milestone", "give the project with a milestone name"))?,
            ),
            _ => None,
        };
        let label_id = match filter.label.as_deref() {
            Some(wanted) => Some(
                loaded
                    .labels
                    .iter()
                    .filter(|l| l.project_id.is_none() || l.project_id == project_id)
                    .find(|l| l.id == wanted || l.name.eq_ignore_ascii_case(wanted))
                    .map(|l| l.id.clone())
                    .ok_or_else(|| Error::invalid("label", format!("unknown label `{wanted}`")))?,
            ),
            None => None,
        };
        let assignee_id = match filter.assignee.as_deref() {
            Some(wanted) => Some(
                loaded
                    .actor(wanted)
                    .map(|a| a.id.clone())
                    .ok_or_else(|| Error::invalid("assignee", format!("unknown actor `{wanted}`")))?,
            ),
            None => None,
        };
        let repository_id = match filter.repository.as_deref() {
            Some(wanted) => Some(
                tx.repositories()?
                    .into_iter()
                    .filter(|r| project_id.as_ref().is_none_or(|p| r.project_id == *p))
                    .find(|r| r.id == wanted || r.name.eq_ignore_ascii_case(wanted))
                    .map(|r| r.id)
                    .ok_or_else(|| Error::invalid("repository", format!("unknown repository `{wanted}`")))?,
            ),
            None => None,
        };
        Ok(TicketQuery {
            project_id,
            without_project: filter.without_project.unwrap_or(false),
            categories: filter.category.clone().unwrap_or_default(),
            status_id: match filter.status.as_deref() {
                Some(wanted) => Some(loaded.resolve_status(wanted)?.id.clone()),
                None => None,
            },
            milestone_id,
            label_id,
            assignee_id,
            repository_id,
            type_id: match filter.r#type.as_deref() {
                Some(wanted) => Some(loaded.resolve_type(wanted)?.id.clone()),
                None => None,
            },
            priority: filter.priority,
            text: TicketQuery::from_filter_text(filter),
            include_deleted: filter.in_trash.unwrap_or(false),
            only_deleted: filter.in_trash.unwrap_or(false),
            ids: None,
        })
    }

    /// Ticket summaries, in board order (status, then position), paginated by an opaque cursor.
    pub fn list_tickets(&self, filter: &TicketFilter) -> Result<Page<TicketSummary>> {
        let limit = filter.limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE) as usize;
        let offset: usize = match filter.cursor.as_deref() {
            Some(cursor) => cursor
                .parse()
                .map_err(|_| Error::invalid("cursor", "not a cursor this server handed out"))?,
            None => 0,
        };
        self.read(|tx| {
            let loaded = Loaded::load(tx)?;
            let query = Self::query_of(tx, &loaded, filter)?;
            let mut rows = tx.list_tickets(&query)?;
            if let Some(blocked) = filter.blocked {
                rows.retain(|row| (row.ticket.blocked_manual || row.open_dependencies > 0) == blocked);
            }
            let order: HashMap<&str, &str> = loaded
                .statuses
                .iter()
                .map(|s| (s.id.as_str(), s.position.as_str()))
                .collect();
            rows.sort_by(|a, b| {
                order
                    .get(a.ticket.status_id.as_str())
                    .cmp(&order.get(b.ticket.status_id.as_str()))
                    .then_with(|| a.ticket.position.cmp(&b.ticket.position))
            });
            let total = rows.len();
            let page: Vec<TicketListRow> = rows.into_iter().skip(offset).take(limit).collect();
            let next_cursor = (offset + limit < total).then(|| (offset + limit).to_string());
            Ok(Page {
                items: self.summaries(tx, &loaded, page)?,
                next_cursor,
                total: total as u32,
            })
        })
    }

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

    fn activity_view(loaded: &Loaded, row: ActivityRow) -> Activity {
        Activity {
            actor: actor_ref(&loaded.actors, &row.actor_id),
            id: row.id,
            entity_type: row.entity_type,
            entity_id: row.entity_id,
            ticket_id: row.ticket_id,
            project_id: row.project_id,
            kind: row.kind,
            payload: row.payload,
            created_at: row.created_at,
        }
    }

    /// The history of a ticket, oldest first: comments and events, each with its actor.
    pub fn ticket_activity(&self, key: &str) -> Result<Vec<Activity>> {
        self.read(|tx| {
            let loaded = Loaded::load(tx)?;
            let ticket = find_ticket_any(tx, key)?;
            Ok(tx
                .ticket_activity(&ticket.id)?
                .into_iter()
                .map(|row| Self::activity_view(&loaded, row))
                .collect())
        })
    }

    /// The entries written after `after_id`, so a client refreshes only what changed.
    pub fn activity_since(&self, after_id: i64, limit: u32) -> Result<Vec<ActivityEvent>> {
        self.read(|tx| {
            Ok(tx
                .activity_since(after_id, limit.clamp(1, 5000))?
                .into_iter()
                .map(|row| ActivityEvent {
                    id: row.id,
                    entity_type: row.entity_type,
                    entity_id: row.entity_id,
                    ticket_id: row.ticket_id,
                    project_id: row.project_id,
                    kind: row.kind,
                })
                .collect())
        })
    }

    pub fn last_activity_id(&self) -> Result<i64> {
        self.read(|tx| tx.last_activity_id())
    }

    pub fn actor_activity(&self) -> Result<Vec<ActorActivity>> {
        self.read(|tx| {
            let stats: HashMap<String, (u32, String)> = tx
                .activity_per_actor()?
                .into_iter()
                .map(|(id, n, last)| (id, (n, last)))
                .collect();
            let mut out: Vec<ActorActivity> = tx
                .actors()?
                .into_iter()
                .map(|actor| {
                    let (actions, last) = stats
                        .get(&actor.id)
                        .cloned()
                        .map_or((0, None), |(n, last)| (n, Some(last)));
                    ActorActivity {
                        actor,
                        actions,
                        last_seen_at: last,
                    }
                })
                .collect();
            out.sort_by(|a, b| b.last_seen_at.cmp(&a.last_seen_at));
            Ok(out)
        })
    }

    /// Ticket keys and titles matching a text, for the command palette: an exact key comes first.
    pub fn search(&self, text: &str, include_closed: bool, limit: u32) -> Result<Vec<TicketSummary>> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(Vec::new());
        }
        let exact = self.read(|tx| Ok(find_ticket(tx, text).ok().map(|t| t.id)))?;
        let mut categories = vec![Category::Triage, Category::Draft, Category::Ready, Category::InProgress];
        if include_closed {
            categories.extend([Category::Done, Category::Cancelled]);
        }
        let filter = TicketFilter {
            query: Some(text.to_owned()),
            category: Some(categories),
            limit: Some(limit),
            ..TicketFilter::default()
        };
        let mut found = self.list_tickets(&filter)?.items;
        if let Some(id) = exact {
            found.retain(|t| t.id != id);
            let ticket = self.read(|tx| {
                let loaded = Loaded::load(tx)?;
                let rows = tx.list_tickets(&TicketQuery {
                    ids: Some(vec![id.clone()]),
                    ..Default::default()
                })?;
                self.summaries(tx, &loaded, rows)
            })?;
            found.splice(0..0, ticket);
        }
        found.truncate(limit as usize);
        Ok(found)
    }
}
