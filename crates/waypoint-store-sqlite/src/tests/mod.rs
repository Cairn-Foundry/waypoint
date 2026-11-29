// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The rules of the core, run against a real SQLite workspace. Every name and value here is invented.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde_json::json;
use waypoint_api::{ErrorCode, NewProject, NewRepository, NewTicket, TicketPatch};
use waypoint_core::{ActorCtx, Error, Workspace};

use crate::SqliteStore;

mod activity;
mod backups;
mod config;
mod migrations;
mod preferences;
mod projects;
mod rpc;
mod tickets;
mod workflow;

fn workspace() -> (Workspace, ActorCtx) {
    let ws = Workspace::new(Arc::new(SqliteStore::in_memory().expect("store")));
    ws.initialize("en", "Sam Example").expect("init");
    let human = ws.human_ctx().expect("human");
    (ws, human)
}

/// A workspace whose clock the test moves.
fn timed() -> (Workspace, ActorCtx, Arc<Mutex<DateTime<Utc>>>) {
    let now = Arc::new(Mutex::new(
        DateTime::parse_from_rfc3339("2026-11-02T09:00:00Z")
            .expect("time")
            .with_timezone(&Utc),
    ));
    let clock = now.clone();
    let ws = Workspace::with_clock(
        Arc::new(SqliteStore::in_memory().expect("store")),
        Arc::new(move || *clock.lock().expect("clock")),
    );
    ws.initialize("en", "Sam Example").expect("init");
    let human = ws.human_ctx().expect("human");
    (ws, human, now)
}

fn project(ws: &Workspace, ctx: &ActorCtx, key: &str, with_repository: bool) {
    ws.create_project(
        ctx,
        NewProject {
            key: key.into(),
            name: format!("Demo {key}"),
            description: None,
            color: None,
            icon: None,
            repositories: with_repository.then(|| {
                vec![NewRepository {
                    name: "demo-app".into(),
                    remote_url: "https://git.example.com/demo/app.git".into(),
                    local_path: None,
                    default_branch: None,
                }]
            }),
        },
    )
    .expect("project");
}

fn ticket(title: &str) -> NewTicket {
    NewTicket {
        title: title.into(),
        description: None,
        r#type: None,
        status: None,
        priority: None,
        milestone: None,
        repository: None,
        acceptance_criteria: None,
        subtasks: None,
        labels: None,
        custom_fields: None,
        depends_on: None,
        assignees: None,
    }
}

fn ready_ticket(title: &str) -> NewTicket {
    NewTicket {
        description: Some("Some context".into()),
        acceptance_criteria: Some(vec!["It works".into()]),
        ..ticket(title)
    }
}

fn code(error: Error) -> ErrorCode {
    error.code()
}

fn empty_patch() -> TicketPatch {
    serde_json::from_value(json!({})).expect("patch")
}
