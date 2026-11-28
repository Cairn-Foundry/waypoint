// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Fills a throwaway workspace with invented projects and tickets, to try the application at scale.
//!
//! `cargo run --release -p waypoint-store-sqlite --example seed -- /tmp/waypoint-demo.db [projects] [tickets]`

use std::path::PathBuf;
use std::sync::Arc;

use waypoint_store_sqlite::SqliteStore;

#[path = "../tests/support/mod.rs"]
mod support;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next().map(PathBuf::from) else {
        eprintln!("usage: seed <database> [projects=50] [tickets per project=100]");
        std::process::exit(2);
    };
    let projects: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(50);
    let tickets: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(100);
    let store = SqliteStore::open(&path).expect("open the workspace");
    let ws = waypoint_core::Workspace::new(Arc::new(store));
    let started = std::time::Instant::now();
    support::seed(&ws, projects, tickets);
    println!(
        "{} projects and {} tickets in {:?} -> {}",
        projects,
        projects * tickets,
        started.elapsed(),
        path.display()
    );
}
