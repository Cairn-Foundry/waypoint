// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A workspace written at every earlier schema, full of data, opened by this version: nothing is lost and
//! the search still finds it.

use std::path::Path;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::json;
use waypoint_api::{Category, LinkKind, TicketFilter};
use waypoint_core::{ActorCtx, Workspace};

use super::project;
use crate::SqliteStore;
use crate::schema::MIGRATIONS;

fn at_fixed_time(store: SqliteStore) -> Workspace {
    let now = DateTime::parse_from_rfc3339("2026-11-20T09:00:00Z")
        .expect("time")
        .with_timezone(&Utc);
    Workspace::with_clock(Arc::new(store), Arc::new(move || now))
}

/// A workspace that uses every table: labels, custom fields, a milestone, links, comments, checklists,
/// dependencies, assignees, a key alias and the activity of all of it.
fn filled(path: &Path) -> (Workspace, ActorCtx) {
    let ws = at_fixed_time(SqliteStore::open(path).expect("store"));
    ws.initialize("fr", "Sam Example").expect("init");
    let me = ws.human_ctx().expect("human");
    project(&ws, &me, "DEMO", true);
    ws.create_milestone(
        &me,
        serde_json::from_value(json!({ "project": "DEMO", "name": "First cut", "target_date": "2026-12-15" }))
            .expect("milestone"),
    )
    .expect("milestone");
    ws.create_custom_field(
        &me,
        serde_json::from_value(json!({
            "key": "effort", "name": "Effort", "field_type": "select",
            "options": [{ "name": "S" }, { "name": "M" }], "show_on_card": true,
        }))
        .expect("field"),
    )
    .expect("field");
    ws.create_custom_field(
        &me,
        serde_json::from_value(json!({ "key": "notes", "name": "Notes", "field_type": "text" })).expect("field"),
    )
    .expect("field");
    let tickets = serde_json::from_value(json!([
        {
            "title": "Résumé de la sauvegarde", "description": "Une élève vérifie la copie nocturne.",
            "milestone": "First cut", "repository": "demo-app", "priority": "high",
            "acceptance_criteria": ["The copy opens"], "subtasks": ["Write the check"],
            "labels": ["backend", "nightly"], "custom_fields": { "effort": "M", "notes": "Sample note" },
            "assignees": ["sam-example"],
        },
        { "title": "Export the roadmap", "description": "A markdown copy.", "depends_on": ["#1"], "labels": ["backend"] },
        { "title": "Dropped idea", "status": "ready", "description": "Some context", "acceptance_criteria": ["Done"] },
    ]))
    .expect("tickets");
    ws.create_tickets(&me, "DEMO", tickets).expect("tickets");
    ws.add_comment(&me, "DEMO-1", "Checked on a sample workspace.")
        .expect("comment");
    ws.add_link(
        &me,
        "DEMO-1",
        "https://git.example.com/demo/app/-/merge_requests/7",
        LinkKind::MergeRequest,
        Some("Nightly check"),
    )
    .expect("link");
    let started = ws
        .configuration()
        .expect("config")
        .statuses
        .into_iter()
        .find(|status| status.category == Category::InProgress)
        .expect("a status in progress");
    ws.set_status(&me, "DEMO-3", &started.name, true, Some("Started"))
        .expect("status");
    ws.update_ticket(
        &me,
        "DEMO-2",
        serde_json::from_value(json!({ "title": "Export the whole roadmap" })).expect("patch"),
    )
    .expect("update");
    // A ticket moved to another project leaves an alias of its old key behind.
    project(&ws, &me, "SAMPLE", false);
    ws.update_ticket(
        &me,
        "DEMO-3",
        serde_json::from_value(json!({ "project": "SAMPLE" })).expect("patch"),
    )
    .expect("move");
    (ws, me)
}

/// Copies every table `old` has from the workspace at `source`, by the columns both know. The tickets go
/// through the triggers of the old schema, which fill its full-text index as that version did.
fn copy_rows(old: &rusqlite::Connection, source: &Path) {
    old.execute("ATTACH DATABASE ?1 AS source", [source.to_string_lossy()])
        .expect("attach");
    old.execute_batch("PRAGMA foreign_keys = OFF").expect("no checks");
    let tables: Vec<String> = old
        .prepare(
            "SELECT name FROM pragma_table_list WHERE schema = 'main' AND type = 'table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'",
        )
        .expect("tables")
        .query_map([], |row| row.get(0))
        .expect("tables")
        .collect::<rusqlite::Result<_>>()
        .expect("tables");
    for table in tables {
        let columns: Vec<String> = old
            .prepare("SELECT name FROM pragma_table_info(?1) WHERE name IN (SELECT name FROM pragma_table_info(?1, 'source'))")
            .expect("columns")
            .query_map([&table], |row| row.get(0))
            .expect("columns")
            .collect::<rusqlite::Result<_>>()
            .expect("columns");
        let columns = columns.join(", ");
        old.execute_batch(&format!(
            "INSERT INTO main.{table} ({columns}) SELECT {columns} FROM source.{table}"
        ))
        .expect("copy");
    }
    old.execute_batch("DETACH DATABASE source").expect("detach");
}

#[test]
fn a_workspace_of_every_earlier_schema_keeps_its_data_and_its_search() {
    let dir = tempfile::tempdir().expect("dir");
    let current = dir.path().join("current.db");
    let (ws, me) = filled(&current);
    let all = TicketFilter::default();
    let keys: Vec<String> = ws
        .list_tickets(&all)
        .expect("list")
        .items
        .into_iter()
        .map(|t| t.key)
        .collect();
    assert_eq!(keys.len(), 3, "{keys:?}");

    for version in 1..MIGRATIONS.len() {
        let path = dir.path().join(format!("schema-{version}.db"));
        {
            let old = rusqlite::Connection::open(&path).expect("open");
            for migration in &MIGRATIONS[..version] {
                old.execute_batch(migration).expect("old schema");
            }
            old.execute_batch(&format!("PRAGMA user_version = {version}"))
                .expect("version");
            copy_rows(&old, &current);
        }

        let store = SqliteStore::open(&path).expect("migrated");
        assert_eq!(store.schema_version().expect("version"), MIGRATIONS.len());
        assert_eq!(store.integrity_check().expect("integrity"), Vec::<String>::new());
        let migrated = at_fixed_time(store);
        let context = format!("from schema {version}");

        let (before, after) = (
            ws.configuration().expect("config"),
            migrated.configuration().expect("config"),
        );
        assert_eq!(after.statuses, before.statuses, "{context}");
        assert_eq!(after.types, before.types, "{context}");
        assert_eq!(after.custom_fields, before.custom_fields, "{context}");
        assert_eq!(after.labels, before.labels, "{context}");
        assert_eq!(
            migrated.list_projects(true).expect("projects"),
            ws.list_projects(true).expect("projects")
        );
        assert_eq!(
            migrated.list_tickets(&all).expect("list"),
            ws.list_tickets(&all).expect("list")
        );
        for key in &keys {
            assert_eq!(
                migrated.get_ticket(key).expect("ticket"),
                ws.get_ticket(key).expect("ticket"),
                "{key} {context}"
            );
            assert_eq!(
                migrated.ticket_activity(key).expect("activity"),
                ws.ticket_activity(key).expect("activity"),
                "{key} {context}"
            );
        }
        assert_eq!(
            migrated.get_ticket("DEMO-3").expect("alias").key,
            "SAMPLE-1",
            "{context}"
        );
        assert_eq!(
            migrated.activity_since(0, 500).expect("activity"),
            ws.activity_since(0, 500).expect("activity")
        );

        // The full-text index the old schema filled answers like the current one, accents folded.
        for text in ["eleve", "sauvegarde", "whole roadmap", "SAMPLE-1"] {
            let found: Vec<String> = migrated
                .search(text, true, 10)
                .expect("search")
                .into_iter()
                .map(|t| t.key)
                .collect();
            let expected: Vec<String> = ws
                .search(text, true, 10)
                .expect("search")
                .into_iter()
                .map(|t| t.key)
                .collect();
            assert!(!found.is_empty(), "{text} {context}");
            assert_eq!(found, expected, "{text} {context}");
        }

        // And it keeps up with writes made after the migration.
        migrated
            .update_ticket(
                &me,
                "DEMO-1",
                serde_json::from_value(json!({ "title": "Nightly copy check" })).expect("patch"),
            )
            .expect("update");
        assert!(
            migrated
                .search("sauvegarde", true, 10)
                .expect("search")
                .iter()
                .all(|t| t.key != "DEMO-1")
        );
        assert_eq!(
            migrated.search("nightly copy", true, 10).expect("search")[0].key,
            "DEMO-1"
        );
        drop(migrated);
        rusqlite::Connection::open(&path)
            .expect("open")
            .execute_batch("INSERT INTO ticket_fts(ticket_fts, rank) VALUES ('integrity-check', 1)")
            .expect("the index matches the tickets");
    }
}
