// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The rows of the core, read and written with plain SQL inside one transaction.

use rusqlite::types::Value as SqlValue;
use rusqlite::{OptionalExtension, Row, params, params_from_iter};
use serde_json::Value;
use waypoint_api::{
    Actor, ActorKind, Category, ChecklistItem, ChecklistKind, CustomField, FieldType, Label, Link, LinkKind,
    MilestoneState, Preferences, Priority, Repository, Status, TicketType,
};
use waypoint_core::store::{ActivityRow, CommentRow, MilestoneRow, ProjectRow, TicketListRow, TicketQuery, TicketRow};
use waypoint_core::{Error, Result, Tx};

use crate::storage;

pub(crate) struct SqliteTx<'a> {
    pub conn: &'a rusqlite::Transaction<'a>,
}

/// A dependency `dt` (status `ds`) that holds back the start of its dependent: open, and not stacked
/// on, as `waypoint_core::rules::is_stacked_dependency` defines it (in progress with a merge request).
const HOLDS_START_SQL: &str = "dt.deleted_at IS NULL AND ds.category NOT IN ('done', 'cancelled')
    AND NOT (ds.category = 'in_progress'
      AND EXISTS (SELECT 1 FROM link dl WHERE dl.ticket_id = dt.id AND dl.kind = 'merge_request'))";

fn json_text(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".into())
}

fn json_of(text: String) -> Value {
    serde_json::from_str(&text).unwrap_or(Value::Null)
}

fn bad_enum(what: &str, value: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        0,
        rusqlite::types::Type::Text,
        format!("unknown {what} `{value}`").into(),
    )
}

fn category(text: String) -> rusqlite::Result<Category> {
    Category::parse(&text).ok_or_else(|| bad_enum("category", &text))
}

const TICKET_COLUMNS: &str = "t.id, t.project_id, t.number, t.title, t.description, t.type_id, t.status_id, t.priority, \
    t.milestone_id, t.repository_id, t.blocked_manual, t.blocked_reason, t.position, t.created_by, t.created_at, \
    t.updated_at, t.status_changed_at, t.started_at, t.completed_at, t.deleted_at";

fn ticket_row(row: &Row<'_>) -> rusqlite::Result<TicketRow> {
    let priority: String = row.get(7)?;
    Ok(TicketRow {
        id: row.get(0)?,
        project_id: row.get(1)?,
        number: row.get(2)?,
        title: row.get(3)?,
        description: row.get(4)?,
        type_id: row.get(5)?,
        status_id: row.get(6)?,
        priority: Priority::parse(&priority).ok_or_else(|| bad_enum("priority", &priority))?,
        milestone_id: row.get(8)?,
        repository_id: row.get(9)?,
        blocked_manual: row.get(10)?,
        blocked_reason: row.get(11)?,
        position: row.get(12)?,
        created_by: row.get(13)?,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
        status_changed_at: row.get(16)?,
        started_at: row.get(17)?,
        completed_at: row.get(18)?,
        deleted_at: row.get(19)?,
    })
}

fn split_ids(text: Option<String>) -> Vec<String> {
    let mut ids: Vec<String> = text
        .map(|t| t.split(',').filter(|s| !s.is_empty()).map(str::to_owned).collect())
        .unwrap_or_default();
    ids.sort();
    ids
}

/// Turns free text into an FTS5 query: every word must start a word of the title or description.
fn fts_query(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(12)
        .map(|w| format!("\"{}\"*", w.replace('"', "")))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

impl SqliteTx<'_> {
    fn all<T>(
        &self,
        sql: &str,
        params: impl rusqlite::Params,
        map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>> {
        let mut statement = self.conn.prepare_cached(sql).map_err(storage)?;
        let rows = statement.query_map(params, map).map_err(storage)?;
        rows.collect::<rusqlite::Result<Vec<T>>>().map_err(storage)
    }

    fn run(&self, sql: &str, params: impl rusqlite::Params) -> Result<usize> {
        self.conn
            .prepare_cached(sql)
            .map_err(storage)?
            .execute(params)
            .map_err(storage)
    }

    fn one_ticket(&self, sql: &str, params: impl rusqlite::Params) -> Result<Option<TicketRow>> {
        self.conn
            .prepare_cached(sql)
            .map_err(storage)?
            .query_row(params, ticket_row)
            .optional()
            .map_err(storage)
    }
}

impl Tx for SqliteTx<'_> {
    fn actors(&self) -> Result<Vec<Actor>> {
        self.all(
            "SELECT id, kind, handle, display_name, created_at FROM actor ORDER BY created_at",
            [],
            |row| {
                let kind: String = row.get(1)?;
                Ok(Actor {
                    id: row.get(0)?,
                    kind: ActorKind::parse(&kind).ok_or_else(|| bad_enum("actor kind", &kind))?,
                    handle: row.get(2)?,
                    display_name: row.get(3)?,
                    created_at: row.get(4)?,
                })
            },
        )
    }

    fn insert_actor(&mut self, actor: &Actor) -> Result<()> {
        self.run(
            "INSERT INTO actor (id, kind, handle, display_name, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET display_name = excluded.display_name, handle = excluded.handle",
            params![
                actor.id,
                actor.kind.as_str(),
                actor.handle,
                actor.display_name,
                actor.created_at
            ],
        )?;
        Ok(())
    }

    fn preferences(&self, actor_id: &str) -> Result<Option<Preferences>> {
        self.conn
            .query_row(
                "SELECT theme, language FROM actor_preference WHERE actor_id = ?1",
                [actor_id],
                |row| {
                    Ok(Preferences {
                        theme: row.get(0)?,
                        language: row.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(storage)
    }

    fn set_preferences(&mut self, actor_id: &str, preferences: &Preferences) -> Result<()> {
        self.run(
            "INSERT INTO actor_preference (actor_id, theme, language) VALUES (?1, ?2, ?3)
             ON CONFLICT(actor_id) DO UPDATE SET theme = excluded.theme, language = excluded.language",
            params![actor_id, preferences.theme, preferences.language],
        )?;
        Ok(())
    }

    fn setting(&self, key: &str) -> Result<Option<Value>> {
        let text: Option<String> = self
            .conn
            .query_row("SELECT value FROM setting WHERE key = ?1", [key], |row| row.get(0))
            .optional()
            .map_err(storage)?;
        Ok(text.map(json_of))
    }

    fn set_setting(&mut self, key: &str, value: &Value) -> Result<()> {
        self.run(
            "INSERT INTO setting (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, json_text(value)],
        )?;
        Ok(())
    }

    fn statuses(&self) -> Result<Vec<Status>> {
        self.all(
            "SELECT id, category, name, color, position, is_default, archived_at FROM status ORDER BY position",
            [],
            |row| {
                Ok(Status {
                    id: row.get(0)?,
                    category: category(row.get(1)?)?,
                    name: row.get(2)?,
                    color: row.get(3)?,
                    position: row.get(4)?,
                    is_default: row.get(5)?,
                    archived_at: row.get(6)?,
                })
            },
        )
    }

    fn upsert_status(&mut self, s: &Status) -> Result<()> {
        self.run(
            "INSERT INTO status (id, category, name, color, position, is_default, archived_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET category = excluded.category, name = excluded.name, color = excluded.color,
               position = excluded.position, is_default = excluded.is_default, archived_at = excluded.archived_at",
            params![s.id, s.category.as_str(), s.name, s.color, s.position, s.is_default, s.archived_at],
        )?;
        Ok(())
    }

    fn ticket_types(&self) -> Result<Vec<TicketType>> {
        self.all(
            "SELECT id, name, icon, color, template, position, archived_at FROM ticket_type ORDER BY position",
            [],
            |row| {
                Ok(TicketType {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    icon: row.get(2)?,
                    color: row.get(3)?,
                    template: row.get(4)?,
                    position: row.get(5)?,
                    archived_at: row.get(6)?,
                })
            },
        )
    }

    fn upsert_ticket_type(&mut self, t: &TicketType) -> Result<()> {
        self.run(
            "INSERT INTO ticket_type (id, name, icon, color, template, position, archived_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, icon = excluded.icon, color = excluded.color,
               template = excluded.template, position = excluded.position, archived_at = excluded.archived_at",
            params![t.id, t.name, t.icon, t.color, t.template, t.position, t.archived_at],
        )?;
        Ok(())
    }

    fn custom_fields(&self) -> Result<Vec<CustomField>> {
        self.all(
            "SELECT id, key, name, type, options, type_ids, required_for_ready, show_on_card, position, archived_at FROM custom_field ORDER BY position",
            [],
            |row| {
                let field_type: String = row.get(3)?;
                Ok(CustomField {
                    id: row.get(0)?,
                    key: row.get(1)?,
                    name: row.get(2)?,
                    field_type: FieldType::parse(&field_type).ok_or_else(|| bad_enum("field type", &field_type))?,
                    options: serde_json::from_str(&row.get::<_, String>(4)?).unwrap_or_default(),
                    type_ids: serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or_default(),
                    required_for_ready: row.get(6)?,
                    show_on_card: row.get(7)?,
                    position: row.get(8)?,
                    archived_at: row.get(9)?,
                })
            },
        )
    }

    fn upsert_custom_field(&mut self, f: &CustomField) -> Result<()> {
        let options = serde_json::to_string(&f.options).map_err(|e| Error::Storage(e.to_string()))?;
        let type_ids = serde_json::to_string(&f.type_ids).map_err(|e| Error::Storage(e.to_string()))?;
        self.run(
            "INSERT INTO custom_field (id, key, name, type, options, type_ids, required_for_ready, show_on_card, position, archived_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET key = excluded.key, name = excluded.name, type = excluded.type, options = excluded.options,
               type_ids = excluded.type_ids, required_for_ready = excluded.required_for_ready, show_on_card = excluded.show_on_card,
               position = excluded.position, archived_at = excluded.archived_at",
            params![f.id, f.key, f.name, f.field_type.as_str(), options, type_ids, f.required_for_ready, f.show_on_card, f.position, f.archived_at],
        )?;
        Ok(())
    }

    fn labels(&self) -> Result<Vec<Label>> {
        self.all(
            "SELECT id, project_id, name, color FROM label ORDER BY name COLLATE NOCASE",
            [],
            |row| {
                Ok(Label {
                    id: row.get(0)?,
                    project_id: row.get(1)?,
                    name: row.get(2)?,
                    color: row.get(3)?,
                })
            },
        )
    }

    fn upsert_label(&mut self, l: &Label) -> Result<()> {
        self.run(
            "INSERT INTO label (id, project_id, name, color) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, color = excluded.color",
            params![l.id, l.project_id, l.name, l.color],
        )?;
        Ok(())
    }

    fn delete_label(&mut self, id: &str) -> Result<()> {
        self.run("DELETE FROM label WHERE id = ?1", [id])?;
        Ok(())
    }

    fn projects(&self) -> Result<Vec<ProjectRow>> {
        self.all(
            "SELECT id, key, name, description, color, icon, default_type_id, is_favorite, ticket_seq, archived_at, created_at FROM project ORDER BY key",
            [],
            |row| {
                Ok(ProjectRow {
                    id: row.get(0)?,
                    key: row.get(1)?,
                    name: row.get(2)?,
                    description: row.get(3)?,
                    color: row.get(4)?,
                    icon: row.get(5)?,
                    default_type_id: row.get(6)?,
                    is_favorite: row.get(7)?,
                    ticket_seq: row.get(8)?,
                    archived_at: row.get(9)?,
                    created_at: row.get(10)?,
                })
            },
        )
    }

    fn upsert_project(&mut self, p: &ProjectRow) -> Result<()> {
        self.run(
            "INSERT INTO project (id, key, name, description, color, icon, default_type_id, is_favorite, ticket_seq, archived_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET key = excluded.key, name = excluded.name, description = excluded.description,
               color = excluded.color, icon = excluded.icon, default_type_id = excluded.default_type_id,
               is_favorite = excluded.is_favorite, ticket_seq = excluded.ticket_seq, archived_at = excluded.archived_at",
            params![p.id, p.key, p.name, p.description, p.color, p.icon, p.default_type_id, p.is_favorite, p.ticket_seq, p.archived_at, p.created_at],
        )?;
        Ok(())
    }

    fn repositories(&self) -> Result<Vec<Repository>> {
        self.all("SELECT id, project_id, name, remote_url, local_path, default_branch FROM repository ORDER BY name COLLATE NOCASE", [], |row| {
            Ok(Repository {
                id: row.get(0)?,
                project_id: row.get(1)?,
                name: row.get(2)?,
                remote_url: row.get(3)?,
                local_path: row.get(4)?,
                default_branch: row.get(5)?,
            })
        })
    }

    fn upsert_repository(&mut self, r: &Repository) -> Result<()> {
        self.run(
            "INSERT INTO repository (id, project_id, name, remote_url, local_path, default_branch) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, remote_url = excluded.remote_url,
               local_path = excluded.local_path, default_branch = excluded.default_branch",
            params![r.id, r.project_id, r.name, r.remote_url, r.local_path, r.default_branch],
        )?;
        Ok(())
    }

    fn delete_repository(&mut self, id: &str) -> Result<()> {
        self.run("DELETE FROM repository WHERE id = ?1", [id])?;
        Ok(())
    }

    fn category_counts(&self) -> Result<Vec<(Option<String>, Category, u32)>> {
        self.all(
            "SELECT t.project_id, s.category, count(*) FROM ticket t JOIN status s ON s.id = t.status_id
             WHERE t.deleted_at IS NULL GROUP BY t.project_id, s.category",
            [],
            |row| Ok((row.get(0)?, category(row.get(1)?)?, row.get(2)?)),
        )
    }

    fn last_activity(&self) -> Result<Vec<(String, String)>> {
        self.all(
            "SELECT project_id, max(created_at) FROM activity WHERE project_id IS NOT NULL GROUP BY project_id",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
    }

    fn activity_per_day(&self, since: &str) -> Result<Vec<(String, String, u32)>> {
        self.all(
            "SELECT project_id, substr(created_at, 1, 10) AS day, count(*) FROM activity
             WHERE project_id IS NOT NULL AND created_at >= ?1 GROUP BY project_id, day",
            [since],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
    }

    fn milestones(&self, project_id: Option<&str>) -> Result<Vec<MilestoneRow>> {
        self.all(
            "SELECT id, project_id, name, goal, start_date, target_date, state, position, archived_at FROM milestone
             WHERE ?1 IS NULL OR project_id = ?1 ORDER BY position",
            [project_id],
            |row| {
                let state: String = row.get(6)?;
                Ok(MilestoneRow {
                    id: row.get(0)?,
                    project_id: row.get(1)?,
                    name: row.get(2)?,
                    goal: row.get(3)?,
                    start_date: row.get(4)?,
                    target_date: row.get(5)?,
                    state: MilestoneState::parse(&state).ok_or_else(|| bad_enum("milestone state", &state))?,
                    position: row.get(7)?,
                    archived_at: row.get(8)?,
                })
            },
        )
    }

    fn upsert_milestone(&mut self, m: &MilestoneRow) -> Result<()> {
        self.run(
            "INSERT INTO milestone (id, project_id, name, goal, start_date, target_date, state, position, archived_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, goal = excluded.goal, start_date = excluded.start_date,
               target_date = excluded.target_date, state = excluded.state, position = excluded.position, archived_at = excluded.archived_at",
            params![m.id, m.project_id, m.name, m.goal, m.start_date, m.target_date, m.state.as_str(), m.position, m.archived_at],
        )?;
        Ok(())
    }

    fn milestone_progress(&self) -> Result<Vec<(String, u32, u32)>> {
        self.all(
            "SELECT t.milestone_id, sum(s.category = 'done'), count(*) FROM ticket t JOIN status s ON s.id = t.status_id
             WHERE t.milestone_id IS NOT NULL AND t.deleted_at IS NULL AND s.category <> 'cancelled' GROUP BY t.milestone_id",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
    }

    fn ticket(&self, id: &str) -> Result<Option<TicketRow>> {
        self.one_ticket(&format!("SELECT {TICKET_COLUMNS} FROM ticket t WHERE t.id = ?1"), [id])
    }

    fn ticket_by_number(&self, project_id: Option<&str>, number: u32) -> Result<Option<TicketRow>> {
        self.one_ticket(
            &format!("SELECT {TICKET_COLUMNS} FROM ticket t WHERE ifnull(t.project_id, '') = ifnull(?1, '') AND t.number = ?2"),
            params![project_id, number],
        )
    }

    fn ticket_by_alias(&self, key: &str) -> Result<Option<TicketRow>> {
        self.one_ticket(
            &format!(
                "SELECT {TICKET_COLUMNS} FROM ticket t JOIN ticket_key_alias a ON a.ticket_id = t.id WHERE a.key = ?1"
            ),
            [key],
        )
    }

    fn aliases(&self, ticket_id: &str) -> Result<Vec<String>> {
        self.all(
            "SELECT key FROM ticket_key_alias WHERE ticket_id = ?1 ORDER BY key",
            [ticket_id],
            |row| row.get(0),
        )
    }

    fn insert_alias(&mut self, key: &str, ticket_id: &str) -> Result<()> {
        self.run(
            "INSERT INTO ticket_key_alias (key, ticket_id) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET ticket_id = excluded.ticket_id",
            [key, ticket_id],
        )?;
        Ok(())
    }

    fn key_alias_owners(&self, project_key: &str) -> Result<Vec<Option<String>>> {
        // Project keys are capital letters only, so they carry no LIKE wildcard.
        self.all(
            "SELECT DISTINCT t.project_id FROM ticket_key_alias a JOIN ticket t ON t.id = a.ticket_id
             WHERE a.key LIKE ?1 ORDER BY t.project_id",
            [format!("{project_key}-%")],
            |row| row.get(0),
        )
    }

    fn insert_ticket(&mut self, t: &TicketRow) -> Result<()> {
        self.run(
            "INSERT INTO ticket (id, project_id, number, title, description, type_id, status_id, priority, milestone_id, repository_id,
               blocked_manual, blocked_reason, position, created_by, created_at, updated_at, status_changed_at, started_at, completed_at, deleted_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
            params![
                t.id, t.project_id, t.number, t.title, t.description, t.type_id, t.status_id, t.priority.as_str(), t.milestone_id,
                t.repository_id, t.blocked_manual, t.blocked_reason, t.position, t.created_by, t.created_at, t.updated_at,
                t.status_changed_at, t.started_at, t.completed_at, t.deleted_at
            ],
        )?;
        Ok(())
    }

    fn update_ticket(&mut self, t: &TicketRow) -> Result<()> {
        self.run(
            "UPDATE ticket SET project_id = ?2, number = ?3, title = ?4, description = ?5, type_id = ?6, status_id = ?7, priority = ?8,
               milestone_id = ?9, repository_id = ?10, blocked_manual = ?11, blocked_reason = ?12, position = ?13, updated_at = ?14,
               status_changed_at = ?15, started_at = ?16, completed_at = ?17, deleted_at = ?18
             WHERE id = ?1",
            params![
                t.id, t.project_id, t.number, t.title, t.description, t.type_id, t.status_id, t.priority.as_str(), t.milestone_id,
                t.repository_id, t.blocked_manual, t.blocked_reason, t.position, t.updated_at, t.status_changed_at, t.started_at,
                t.completed_at, t.deleted_at
            ],
        )?;
        Ok(())
    }

    fn claim(&mut self, ticket_id: &str, status_id: &str, position: &str, now: &str) -> Result<bool> {
        let changed = self.run(
            &format!(
                "UPDATE ticket SET status_id = ?2, position = ?4, status_changed_at = ?3, updated_at = ?3,
               started_at = coalesce(started_at, ?3)
             WHERE id = ?1 AND deleted_at IS NULL AND blocked_manual = 0
               AND status_id IN (SELECT id FROM status WHERE category = 'ready')
               AND NOT EXISTS (
                 SELECT 1 FROM dependency d JOIN ticket dt ON dt.id = d.depends_on_id JOIN status ds ON ds.id = dt.status_id
                 WHERE d.ticket_id = ?1 AND {HOLDS_START_SQL})"
            ),
            params![ticket_id, status_id, now, position],
        )?;
        Ok(changed == 1)
    }

    fn hard_delete_ticket(&mut self, id: &str) -> Result<()> {
        self.run("DELETE FROM ticket WHERE id = ?1", [id])?;
        Ok(())
    }

    fn list_tickets(&self, q: &TicketQuery) -> Result<Vec<TicketListRow>> {
        let mut sql = format!(
            "SELECT {TICKET_COLUMNS}, p.key, s.category,
               (SELECT count(*) FROM checklist_item c WHERE c.ticket_id = t.id AND c.kind = 'criterion' AND c.checked = 1),
               (SELECT count(*) FROM checklist_item c WHERE c.ticket_id = t.id AND c.kind = 'criterion'),
               (SELECT count(*) FROM checklist_item c WHERE c.ticket_id = t.id AND c.kind = 'subtask' AND c.checked = 1),
               (SELECT count(*) FROM checklist_item c WHERE c.ticket_id = t.id AND c.kind = 'subtask'),
               (SELECT count(*) FROM dependency d JOIN ticket dt ON dt.id = d.depends_on_id JOIN status ds ON ds.id = dt.status_id
                  WHERE d.ticket_id = t.id AND {HOLDS_START_SQL}),
               (SELECT group_concat(a.actor_id) FROM ticket_assignee a WHERE a.ticket_id = t.id),
               (SELECT group_concat(l.label_id) FROM ticket_label l WHERE l.ticket_id = t.id)
             FROM ticket t JOIN status s ON s.id = t.status_id LEFT JOIN project p ON p.id = t.project_id WHERE 1 = 1"
        );
        let mut values: Vec<SqlValue> = Vec::new();
        let mut bind = |sql: &mut String, clause: &str, value: SqlValue| {
            values.push(value);
            sql.push_str(&clause.replace('?', &format!("?{}", values.len())));
        };
        if q.only_deleted {
            sql.push_str(" AND t.deleted_at IS NOT NULL");
        } else if !q.include_deleted {
            sql.push_str(" AND t.deleted_at IS NULL");
        }
        if let Some(id) = &q.project_id {
            bind(&mut sql, " AND t.project_id = ?", id.clone().into());
        }
        if q.without_project {
            sql.push_str(" AND t.project_id IS NULL");
        }
        if !q.categories.is_empty() {
            let list = q
                .categories
                .iter()
                .map(|c| format!("'{}'", c.as_str()))
                .collect::<Vec<_>>()
                .join(", ");
            sql.push_str(&format!(" AND s.category IN ({list})"));
        }
        if let Some(id) = &q.status_id {
            bind(&mut sql, " AND t.status_id = ?", id.clone().into());
        }
        if let Some(id) = &q.milestone_id {
            bind(&mut sql, " AND t.milestone_id = ?", id.clone().into());
        }
        if let Some(id) = &q.repository_id {
            bind(&mut sql, " AND t.repository_id = ?", id.clone().into());
        }
        if let Some(id) = &q.type_id {
            bind(&mut sql, " AND t.type_id = ?", id.clone().into());
        }
        if let Some(priority) = q.priority {
            bind(&mut sql, " AND t.priority = ?", priority.as_str().to_owned().into());
        }
        if let Some(id) = &q.label_id {
            bind(
                &mut sql,
                " AND EXISTS (SELECT 1 FROM ticket_label l WHERE l.ticket_id = t.id AND l.label_id = ?)",
                id.clone().into(),
            );
        }
        if let Some(id) = &q.assignee_id {
            bind(
                &mut sql,
                " AND EXISTS (SELECT 1 FROM ticket_assignee a WHERE a.ticket_id = t.id AND a.actor_id = ?)",
                id.clone().into(),
            );
        }
        if let Some(text) = &q.text {
            match fts_query(text) {
                Some(query) => bind(
                    &mut sql,
                    " AND t.rowid IN (SELECT rowid FROM ticket_fts WHERE ticket_fts MATCH ?)",
                    query.into(),
                ),
                None => sql.push_str(" AND 0"),
            }
        }
        if let Some(ids) = &q.ids {
            if ids.is_empty() {
                sql.push_str(" AND 0");
            } else {
                let start = values.len();
                values.extend(ids.iter().cloned().map(SqlValue::from));
                let marks = (start + 1..=values.len())
                    .map(|i| format!("?{i}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                sql.push_str(&format!(" AND t.id IN ({marks})"));
            }
        }
        let mut statement = self.conn.prepare(&sql).map_err(storage)?;
        let rows = statement
            .query_map(params_from_iter(values.iter()), |row| {
                Ok(TicketListRow {
                    ticket: ticket_row(row)?,
                    project_key: row.get(20)?,
                    category: category(row.get(21)?)?,
                    criteria_done: row.get(22)?,
                    criteria_total: row.get(23)?,
                    subtasks_done: row.get(24)?,
                    subtasks_total: row.get(25)?,
                    open_dependencies: row.get(26)?,
                    assignee_ids: split_ids(row.get(27)?),
                    label_ids: split_ids(row.get(28)?),
                })
            })
            .map_err(storage)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
    }

    fn last_position(&self, project_id: Option<&str>, status_id: &str) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT max(position) FROM ticket WHERE ifnull(project_id, '') = ifnull(?1, '') AND status_id = ?2",
                params![project_id, status_id],
                |row| row.get(0),
            )
            .map_err(storage)
    }

    fn max_inbox_number(&self) -> Result<u32> {
        self.conn
            .query_row(
                "SELECT ifnull(max(number), 0) FROM ticket WHERE project_id IS NULL",
                [],
                |row| row.get(0),
            )
            .map_err(storage)
    }

    fn checklist(&self, ticket_id: &str) -> Result<Vec<ChecklistItem>> {
        self.all(
            "SELECT id, kind, text, checked, position FROM checklist_item WHERE ticket_id = ?1 ORDER BY position",
            [ticket_id],
            |row| {
                let kind: String = row.get(1)?;
                Ok(ChecklistItem {
                    id: row.get(0)?,
                    kind: ChecklistKind::parse(&kind).ok_or_else(|| bad_enum("checklist kind", &kind))?,
                    text: row.get(2)?,
                    checked: row.get(3)?,
                    position: row.get(4)?,
                })
            },
        )
    }

    fn checklist_owner(&self, item_id: &str) -> Result<Option<String>> {
        self.conn
            .query_row("SELECT ticket_id FROM checklist_item WHERE id = ?1", [item_id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(storage)
    }

    fn upsert_checklist_item(&mut self, ticket_id: &str, item: &ChecklistItem) -> Result<()> {
        self.run(
            "INSERT INTO checklist_item (id, ticket_id, kind, text, checked, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET text = excluded.text, checked = excluded.checked, position = excluded.position",
            params![item.id, ticket_id, item.kind.as_str(), item.text, item.checked, item.position],
        )?;
        Ok(())
    }

    fn delete_checklist_item(&mut self, id: &str) -> Result<()> {
        self.run("DELETE FROM checklist_item WHERE id = ?1", [id])?;
        Ok(())
    }

    fn dependencies(&self, ticket_id: &str) -> Result<Vec<String>> {
        self.all(
            "SELECT depends_on_id FROM dependency WHERE ticket_id = ?1",
            [ticket_id],
            |row| row.get(0),
        )
    }

    fn dependents(&self, ticket_id: &str) -> Result<Vec<String>> {
        self.all(
            "SELECT ticket_id FROM dependency WHERE depends_on_id = ?1",
            [ticket_id],
            |row| row.get(0),
        )
    }

    fn all_dependencies(&self) -> Result<Vec<(String, String)>> {
        self.all("SELECT ticket_id, depends_on_id FROM dependency", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
    }

    fn insert_dependency(&mut self, ticket_id: &str, depends_on_id: &str) -> Result<()> {
        self.run(
            "INSERT OR IGNORE INTO dependency (ticket_id, depends_on_id) VALUES (?1, ?2)",
            [ticket_id, depends_on_id],
        )?;
        Ok(())
    }

    fn delete_dependency(&mut self, ticket_id: &str, depends_on_id: &str) -> Result<()> {
        self.run(
            "DELETE FROM dependency WHERE ticket_id = ?1 AND depends_on_id = ?2",
            [ticket_id, depends_on_id],
        )?;
        Ok(())
    }

    fn assignees(&self, ticket_id: &str) -> Result<Vec<String>> {
        self.all(
            "SELECT actor_id FROM ticket_assignee WHERE ticket_id = ?1 ORDER BY assigned_at",
            [ticket_id],
            |row| row.get(0),
        )
    }

    fn insert_assignee(&mut self, ticket_id: &str, actor_id: &str, by: &str, now: &str) -> Result<()> {
        self.run(
            "INSERT OR IGNORE INTO ticket_assignee (ticket_id, actor_id, assigned_at, assigned_by) VALUES (?1, ?2, ?3, ?4)",
            [ticket_id, actor_id, now, by],
        )?;
        Ok(())
    }

    fn delete_assignee(&mut self, ticket_id: &str, actor_id: &str) -> Result<()> {
        self.run(
            "DELETE FROM ticket_assignee WHERE ticket_id = ?1 AND actor_id = ?2",
            [ticket_id, actor_id],
        )?;
        Ok(())
    }

    fn ticket_labels(&self, ticket_id: &str) -> Result<Vec<String>> {
        self.all(
            "SELECT label_id FROM ticket_label WHERE ticket_id = ?1",
            [ticket_id],
            |row| row.get(0),
        )
    }

    fn insert_ticket_label(&mut self, ticket_id: &str, label_id: &str) -> Result<()> {
        self.run(
            "INSERT OR IGNORE INTO ticket_label (ticket_id, label_id) VALUES (?1, ?2)",
            [ticket_id, label_id],
        )?;
        Ok(())
    }

    fn delete_ticket_label(&mut self, ticket_id: &str, label_id: &str) -> Result<()> {
        self.run(
            "DELETE FROM ticket_label WHERE ticket_id = ?1 AND label_id = ?2",
            [ticket_id, label_id],
        )?;
        Ok(())
    }

    fn links(&self, ticket_id: &str) -> Result<Vec<Link>> {
        self.all(
            "SELECT id, kind, url, title FROM link WHERE ticket_id = ?1 ORDER BY rowid",
            [ticket_id],
            |row| {
                let kind: String = row.get(1)?;
                Ok(Link {
                    id: row.get(0)?,
                    kind: LinkKind::parse(&kind).unwrap_or(LinkKind::Other),
                    url: row.get(2)?,
                    title: row.get(3)?,
                })
            },
        )
    }

    fn link_owner(&self, link_id: &str) -> Result<Option<String>> {
        self.conn
            .query_row("SELECT ticket_id FROM link WHERE id = ?1", [link_id], |row| row.get(0))
            .optional()
            .map_err(storage)
    }

    fn insert_link(&mut self, ticket_id: &str, link: &Link) -> Result<()> {
        self.run(
            "INSERT INTO link (id, ticket_id, kind, url, title) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![link.id, ticket_id, link.kind.as_str(), link.url, link.title],
        )?;
        Ok(())
    }

    fn delete_link(&mut self, id: &str) -> Result<()> {
        self.run("DELETE FROM link WHERE id = ?1", [id])?;
        Ok(())
    }

    fn comments(&self, ticket_id: &str) -> Result<Vec<CommentRow>> {
        self.all(
            "SELECT id, ticket_id, author_id, body, created_at, edited_at FROM comment WHERE ticket_id = ?1 ORDER BY created_at, rowid",
            [ticket_id],
            |row| Ok(CommentRow { id: row.get(0)?, ticket_id: row.get(1)?, author_id: row.get(2)?, body: row.get(3)?, created_at: row.get(4)?, edited_at: row.get(5)? }),
        )
    }

    fn comment(&self, id: &str) -> Result<Option<CommentRow>> {
        self.conn
            .query_row(
                "SELECT id, ticket_id, author_id, body, created_at, edited_at FROM comment WHERE id = ?1",
                [id],
                |row| {
                    Ok(CommentRow {
                        id: row.get(0)?,
                        ticket_id: row.get(1)?,
                        author_id: row.get(2)?,
                        body: row.get(3)?,
                        created_at: row.get(4)?,
                        edited_at: row.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(storage)
    }

    fn upsert_comment(&mut self, c: &CommentRow) -> Result<()> {
        self.run(
            "INSERT INTO comment (id, ticket_id, author_id, body, created_at, edited_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET body = excluded.body, edited_at = excluded.edited_at",
            params![c.id, c.ticket_id, c.author_id, c.body, c.created_at, c.edited_at],
        )?;
        Ok(())
    }

    fn delete_comment(&mut self, id: &str) -> Result<()> {
        self.run("DELETE FROM comment WHERE id = ?1", [id])?;
        Ok(())
    }

    fn field_values(&self, ticket_id: &str) -> Result<Vec<(String, Value)>> {
        self.all(
            "SELECT field_id, value FROM custom_field_value WHERE ticket_id = ?1",
            [ticket_id],
            |row| Ok((row.get(0)?, json_of(row.get(1)?))),
        )
    }

    fn field_values_of(&self, ticket_ids: &[String]) -> Result<Vec<(String, String, Value)>> {
        let mut out = Vec::new();
        // Bounded batches keep the statement under SQLite's variable limit.
        for chunk in ticket_ids.chunks(500) {
            let marks = (1..=chunk.len())
                .map(|i| format!("?{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!("SELECT ticket_id, field_id, value FROM custom_field_value WHERE ticket_id IN ({marks})");
            let mut statement = self.conn.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params_from_iter(chunk.iter()), |row| {
                    Ok((row.get(0)?, row.get(1)?, json_of(row.get(2)?)))
                })
                .map_err(storage)?;
            out.extend(rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)?);
        }
        Ok(out)
    }

    fn set_field_value(&mut self, ticket_id: &str, field_id: &str, value: Option<&Value>) -> Result<()> {
        match value {
            Some(value) => self.run(
                "INSERT INTO custom_field_value (ticket_id, field_id, value) VALUES (?1, ?2, ?3)
                 ON CONFLICT(ticket_id, field_id) DO UPDATE SET value = excluded.value",
                params![ticket_id, field_id, json_text(value)],
            )?,
            None => self.run(
                "DELETE FROM custom_field_value WHERE ticket_id = ?1 AND field_id = ?2",
                [ticket_id, field_id],
            )?,
        };
        Ok(())
    }

    fn values_of_field(&self, field_id: &str) -> Result<Vec<(String, Value)>> {
        self.all(
            "SELECT ticket_id, value FROM custom_field_value WHERE field_id = ?1",
            [field_id],
            |row| Ok((row.get(0)?, json_of(row.get(1)?))),
        )
    }

    fn insert_activity(&mut self, a: &ActivityRow) -> Result<i64> {
        self.run(
            "INSERT INTO activity (actor_id, entity_type, entity_id, ticket_id, project_id, kind, payload, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                a.actor_id,
                a.entity_type,
                a.entity_id,
                a.ticket_id,
                a.project_id,
                a.kind,
                json_text(&a.payload),
                a.created_at
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    fn activity_since(&self, after_id: i64, limit: u32) -> Result<Vec<ActivityRow>> {
        self.all(
            "SELECT id, actor_id, entity_type, entity_id, ticket_id, project_id, kind, payload, created_at FROM activity WHERE id > ?1 ORDER BY id LIMIT ?2",
            params![after_id, limit],
            activity_row,
        )
    }

    fn ticket_activity(&self, ticket_id: &str) -> Result<Vec<ActivityRow>> {
        self.all(
            "SELECT id, actor_id, entity_type, entity_id, ticket_id, project_id, kind, payload, created_at FROM activity WHERE ticket_id = ?1 ORDER BY id",
            [ticket_id],
            activity_row,
        )
    }

    fn last_activity_id(&self) -> Result<i64> {
        self.conn
            .query_row("SELECT ifnull(max(id), 0) FROM activity", [], |row| row.get(0))
            .map_err(storage)
    }

    fn activity_per_actor(&self) -> Result<Vec<(String, u32, String)>> {
        self.all(
            "SELECT actor_id, count(*), max(created_at) FROM activity GROUP BY actor_id",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
    }
}

fn activity_row(row: &Row<'_>) -> rusqlite::Result<ActivityRow> {
    Ok(ActivityRow {
        id: row.get(0)?,
        actor_id: row.get(1)?,
        entity_type: row.get(2)?,
        entity_id: row.get(3)?,
        ticket_id: row.get(4)?,
        project_id: row.get(5)?,
        kind: row.get(6)?,
        payload: json_of(row.get(7)?),
        created_at: row.get(8)?,
    })
}
