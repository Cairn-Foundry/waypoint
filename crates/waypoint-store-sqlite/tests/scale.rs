// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The interactions of the application stay under 100 ms with 50 projects and 5000 tickets.
//!
//! Run in release: `cargo test --release -p waypoint-store-sqlite --test scale -- --ignored --nocapture`

use std::sync::Arc;
use std::time::{Duration, Instant};

use waypoint_api::TicketFilter;
use waypoint_core::Workspace;
use waypoint_store_sqlite::SqliteStore;

mod support;

fn timed<T>(name: &str, budget: Duration, run: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let out = run();
    let elapsed = started.elapsed();
    println!("{name:<28} {elapsed:>10.2?}");
    assert!(elapsed < budget, "{name} took {elapsed:?}, over {budget:?}");
    out
}

#[test]
#[ignore = "seeds 5000 tickets: run on demand, in release"]
fn fifty_projects_and_five_thousand_tickets() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("scale.db");
    {
        let ws = Workspace::new(Arc::new(SqliteStore::open(&path).expect("store")));
        support::seed(&ws, 50, 100);
    }
    let budget = Duration::from_millis(100);
    let ws = timed("open the workspace", Duration::from_secs(1), || {
        let ws = Workspace::new(Arc::new(SqliteStore::open(&path).expect("store")));
        ws.initialize("en", "Sam Example").expect("init");
        ws
    });
    let me = ws.human_ctx().expect("human");
    timed("configuration", budget, || ws.configuration().expect("config"));
    timed("projects", budget, || ws.list_projects(false).expect("projects"));
    let overview = timed("overview", budget, || ws.overview().expect("overview"));
    assert_eq!(overview.projects.len(), 50);
    let board = timed("board of one project", budget, || {
        ws.list_tickets(&TicketFilter {
            project: Some("PAB".into()),
            limit: Some(1000),
            ..TicketFilter::default()
        })
        .expect("list")
    });
    assert_eq!(board.total, 100);
    timed("first page of all tickets", budget, || {
        ws.list_tickets(&TicketFilter::default()).expect("all")
    });
    timed("ticket detail", budget, || ws.get_ticket("PAB-42").expect("ticket"));
    timed("full-text search", budget, || {
        ws.search("settings page", false, 20).expect("search")
    });
    timed("roadmap milestones", budget, || {
        ws.list_milestones(None).expect("milestones")
    });
    let ready = overview.ready.first().map(|t| t.key.clone()).expect("a ready ticket");
    timed("claim a ticket", budget, || {
        ws.claim_ticket(&me, &ready).expect("claim")
    });
    timed("move a ticket", budget, || {
        ws.set_status(&me, &ready, "Done", false, None).expect("done")
    });
}
