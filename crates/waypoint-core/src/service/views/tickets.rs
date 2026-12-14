// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The read models of tickets: one ticket in full, the filtered board list, the search.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;
use waypoint_api::{Category, Comment, Page, Ticket, TicketFilter, TicketRef, TicketSummary};

use super::{DEFAULT_PAGE, MAX_PAGE};
use crate::rules::is_ticket_stale;
use crate::service::milestones::resolve_milestone;
use crate::service::tickets::{dependencies_holding_start, dor_for, key_of};
use crate::service::{find_project, find_ticket, find_ticket_any};
use crate::store::{TicketListRow, TicketQuery, Tx};
use crate::{Error, Loaded, Result, Workspace, actor_ref};

impl Workspace {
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
            let open = dependencies_holding_start(tx, &loaded, &row.id)?;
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

    /// Resolves the names of a filter to ids; an unknown name is a validation error, not an empty list.
    fn query_of(tx: &dyn Tx, loaded: &Loaded, filter: &TicketFilter) -> Result<TicketQuery> {
        let project = match filter.project.as_deref() {
            Some(key) => Some(find_project(tx, key)?),
            None => None,
        };
        let project_id = project.as_ref().map(|p| p.id.clone());
        let milestone_id = match (filter.milestone.as_deref(), &project_id) {
            (Some(wanted), Some(project_id)) => Some(resolve_milestone(tx, project_id, wanted)?.id),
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
            // A cursor is text from the caller: a huge one must end the list, not overflow.
            let end = offset.saturating_add(limit);
            let next_cursor = (end < total).then(|| end.to_string());
            Ok(Page {
                items: self.summaries(tx, &loaded, page)?,
                next_cursor,
                total: total as u32,
            })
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
