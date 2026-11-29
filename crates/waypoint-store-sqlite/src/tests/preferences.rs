// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The theme and the language of each person: the migration that carries the shared values, the own
//! row of the caller, the refusals.

use std::sync::Arc;

use serde_json::json;
use waypoint_api::{ActorKind, ErrorCode, Preferences, PreferencesPatch};
use waypoint_core::{ActorCtx, Workspace, rpc};

use super::{code, workspace};
use crate::SqliteStore;
use crate::schema::MIGRATIONS;

fn ctx(actor_id: &str) -> ActorCtx {
    ActorCtx {
        actor_id: actor_id.into(),
        kind: ActorKind::Human,
        is_admin: false,
    }
}

fn prefs(theme: &str, language: &str) -> Preferences {
    Preferences {
        theme: theme.into(),
        language: language.into(),
    }
}

/// A workspace file as the first schema wrote it, the theme and the language still shared.
fn first_schema_file(path: &std::path::Path, settings: Option<serde_json::Value>) {
    let connection = rusqlite::Connection::open(path).expect("open");
    connection.execute_batch(MIGRATIONS[0]).expect("first schema");
    connection.execute_batch("PRAGMA user_version = 1").expect("version");
    connection
        .execute_batch(
            "INSERT INTO actor VALUES ('sam', 'human', 'sam', 'Sam Example', '2026-11-01T09:00:00Z');
             INSERT INTO actor VALUES ('alex', 'human', 'alex', 'Alex Sample', '2026-11-02T09:00:00Z');
             INSERT INTO actor VALUES ('bot', 'agent', 'demo-agent', 'demo-agent', '2026-11-03T09:00:00Z');",
        )
        .expect("actors");
    if let Some(settings) = settings {
        connection
            .execute(
                "INSERT INTO setting (key, value) VALUES ('settings', ?1)",
                [settings.to_string()],
            )
            .expect("settings");
    }
}

#[test]
fn the_migration_gives_every_human_the_shared_theme_and_language() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("waypoint.db");
    first_schema_file(
        &path,
        Some(json!({
            "dor": { "description": true, "acceptance_criterion": false, "repository": true, "milestone": false },
            "stale_ticket_days": 5,
            "stale_project_days": 21,
            "capture_shortcut": "Alt+Space",
            "theme": "dark",
            "language": "fr",
        })),
    );
    let ws = Workspace::new(Arc::new(SqliteStore::open(&path).expect("migrated")));
    assert_eq!(ws.my_preferences(&ctx("sam")).expect("sam"), prefs("dark", "fr"));
    assert_eq!(ws.my_preferences(&ctx("alex")).expect("alex"), prefs("dark", "fr"));
    let agent = ActorCtx {
        actor_id: "bot".into(),
        kind: ActorKind::Agent,
        is_admin: false,
    };
    assert_eq!(ws.my_preferences(&agent).expect("agent"), Preferences::default());
    let settings = ws.configuration().expect("configuration").settings;
    assert_eq!(
        (
            settings.stale_ticket_days,
            settings.stale_project_days,
            settings.capture_shortcut.as_str()
        ),
        (5, 21, "Alt+Space"),
        "the shared settings survive"
    );
    assert!(!settings.dor.acceptance_criterion);
    let exported = serde_json::to_value(ws.export_config().expect("export")).expect("json");
    assert!(exported["settings"].get("theme").is_none(), "{exported}");
}

#[test]
fn the_migration_falls_back_to_the_system_for_a_missing_or_unknown_value() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("waypoint.db");
    first_schema_file(&path, Some(json!({ "theme": "sepia", "stale_ticket_days": 9 })));
    let ws = Workspace::new(Arc::new(SqliteStore::open(&path).expect("migrated")));
    assert_eq!(ws.my_preferences(&ctx("sam")).expect("sam"), Preferences::default());

    let path = dir.path().join("bare.db");
    first_schema_file(&path, None);
    let ws = Workspace::new(Arc::new(SqliteStore::open(&path).expect("migrated")));
    assert_eq!(ws.my_preferences(&ctx("alex")).expect("alex"), Preferences::default());
}

#[test]
fn a_new_workspace_reads_in_the_language_it_was_seeded_in() {
    let ws = Workspace::new(Arc::new(SqliteStore::in_memory().expect("store")));
    let human = ws.initialize("fr-FR", "Sam Example").expect("init");
    assert_eq!(
        ws.my_preferences(&ctx(&human.id)).expect("prefs"),
        prefs("system", "fr")
    );
}

#[test]
fn a_member_changes_only_their_own_preferences() {
    let (ws, sam) = workspace();
    let alex = ctx(&ws.create_human("alex", "Alex Sample").expect("alex").id);
    assert_eq!(ws.my_preferences(&alex).expect("alex"), Preferences::default());
    let before = ws.my_preferences(&sam).expect("sam");

    let changed = ws
        .update_my_preferences(
            &alex,
            PreferencesPatch {
                theme: Some("dark".into()),
                language: None,
            },
        )
        .expect("update");
    assert_eq!(changed, prefs("dark", "system"));
    // An id in the params never redirects the write: the row is the one of the caller.
    rpc::dispatch(
        &ws,
        &alex,
        "update_my_preferences",
        json!({ "actor_id": sam.actor_id, "language": "fr" }),
    )
    .expect("rpc");
    assert_eq!(ws.my_preferences(&alex).expect("alex"), prefs("dark", "fr"));
    assert_eq!(ws.my_preferences(&sam).expect("sam"), before);

    let events = ws.activity_since(0, 100).expect("activity");
    let logged: Vec<_> = events
        .iter()
        .filter(|e| e.kind == "actor.preferences_updated")
        .collect();
    assert_eq!(logged.len(), 2);
    assert!(
        logged
            .iter()
            .all(|e| e.entity_type == "actor" && e.entity_id == alex.actor_id)
    );
}

#[test]
fn unknown_values_and_agents_are_refused() {
    let (ws, sam) = workspace();
    for patch in [json!({ "theme": "sepia" }), json!({ "language": "de" })] {
        let refused = rpc::dispatch(&ws, &sam, "update_my_preferences", patch).expect_err("refused");
        assert_eq!(code(refused), ErrorCode::ValidationFailed);
    }
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    let refused = ws
        .update_my_preferences(
            &agent,
            PreferencesPatch {
                theme: Some("light".into()),
                language: None,
            },
        )
        .expect_err("agent");
    assert_eq!(code(refused), ErrorCode::Forbidden);
    assert_eq!(ws.my_preferences(&sam).expect("sam"), prefs("system", "en"));
}

/// A configuration file written before the move still imports; its theme and language change nobody.
#[test]
fn an_old_configuration_file_with_a_theme_still_imports() {
    let (ws, sam) = workspace();
    let mut file = serde_json::to_value(ws.export_config().expect("export")).expect("json");
    file["settings"]["theme"] = json!("dark");
    file["settings"]["language"] = json!("fr");
    file["settings"]["stale_ticket_days"] = json!(3);
    rpc::dispatch(&ws, &sam, "import_config", file).expect("import");
    assert_eq!(ws.configuration().expect("configuration").settings.stale_ticket_days, 3);
    assert_eq!(ws.my_preferences(&sam).expect("sam"), prefs("system", "en"));
}

#[test]
fn the_old_default_capture_shortcut_moves_to_the_new_one_and_a_chosen_one_stays() {
    let dir = tempfile::tempdir().expect("dir");
    let shortcut_after = |name: &str, shortcut: &str| {
        let path = dir.path().join(name);
        first_schema_file(
            &path,
            Some(json!({
                "dor": { "description": true, "acceptance_criterion": true, "repository": true, "milestone": false },
                "stale_ticket_days": 4,
                "stale_project_days": 14,
                "capture_shortcut": shortcut,
            })),
        );
        let ws = Workspace::new(Arc::new(SqliteStore::open(&path).expect("migrated")));
        let settings = ws.configuration().expect("configuration").settings;
        assert_eq!(settings.stale_ticket_days, 4, "the other settings survive");
        settings.capture_shortcut
    };
    assert_eq!(
        shortcut_after("old.db", "CommandOrControl+Shift+Space"),
        "CommandOrControl+Shift+Up"
    );
    assert_eq!(shortcut_after("chosen.db", "Alt+Shift+Space"), "Alt+Shift+Space");

    let ws = Workspace::new(Arc::new(SqliteStore::in_memory().expect("store")));
    ws.initialize("en", "Sam Example").expect("init");
    assert_eq!(
        ws.configuration().expect("configuration").settings.capture_shortcut,
        "CommandOrControl+Shift+Up"
    );
}
