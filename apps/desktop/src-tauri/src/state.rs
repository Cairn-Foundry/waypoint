// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The state the shell holds for its whole life: the workspace of this machine and who works in it.

use std::path::PathBuf;
use std::sync::atomic::AtomicI64;
use std::sync::{Arc, Mutex};

use tauri_plugin_global_shortcut::Shortcut;
use waypoint_core::{ActorCtx, Workspace};
use waypoint_store_sqlite::{SqliteStore, backup, paths};

pub struct AppState {
    pub ws: Workspace,
    pub ctx: ActorCtx,
    pub store: Arc<SqliteStore>,
    pub db_path: PathBuf,
    /// The last activity entry the front was told about.
    pub seen: AtomicI64,
    pub shortcut: Mutex<Option<Shortcut>>,
}

/// The language of the system: an application started from the Finder or a menu has no `LANG`.
fn language() -> String {
    sys_locale::get_locale()
        .or_else(|| std::env::var("LANG").ok())
        .unwrap_or_default()
        .to_lowercase()
}

fn human_name() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default()
}

/// Opens the workspace of this machine, creating it on first launch, and takes the daily backup.
pub fn open() -> Result<AppState, String> {
    let db_path = paths::database_path().ok_or("cannot find the data folder of the application")?;
    let store = Arc::new(SqliteStore::open(&db_path).map_err(|e| e.to_string())?);
    let ws = Workspace::new(store.clone());
    ws.initialize(&language(), &human_name()).map_err(|e| e.to_string())?;
    let ctx = ws.human_ctx().map_err(|e| e.to_string())?;
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    // A failed backup must not keep the application closed: it is retried on the next launch.
    let _ = backup::daily(&store, &backup::backup_dir(&db_path), &today);
    let seen = AtomicI64::new(ws.last_activity_id().unwrap_or(0));
    Ok(AppState {
        ws,
        ctx,
        store,
        db_path,
        seen,
        shortcut: Mutex::new(None),
    })
}
