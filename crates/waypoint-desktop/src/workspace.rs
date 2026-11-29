// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The commands on the local workspace: the rpc door into the core, and what needs the file system
//! (backups, the markdown export, the configuration file).

use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use waypoint_api::{BackupInfo, ErrorBody, ErrorCode, ExportResult};
use waypoint_store_sqlite::backup;

use crate::cli::cli_path;
use crate::error::{blocking, from_core, internal};
use crate::state::AppState;

/// A configuration file is a few kilobytes: anything this large is not one.
const MAX_CONFIG_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Serialize)]
pub struct AppInfo {
    version: &'static str,
    db_path: String,
    cli_path: Option<String>,
    backups: Vec<BackupInfo>,
    human_id: String,
    /// `WAYPOINT_PROFILE`: the profile to open at start, as `waypoint mcp --profile` names one.
    start_profile: Option<String>,
}

/// The one door of the front into the core: no rule lives here.
#[tauri::command]
pub async fn rpc(state: State<'_, Arc<AppState>>, method: String, params: Value) -> Result<Value, ErrorBody> {
    let state = state.inner().clone();
    blocking(move || waypoint_core::rpc::dispatch(&state.ws, &state.ctx, &method, params).map_err(from_core)).await
}

#[tauri::command]
pub fn app_info(state: State<'_, Arc<AppState>>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        db_path: state.db_path.to_string_lossy().into_owned(),
        cli_path: cli_path(),
        backups: backup::list(&backup::backup_dir(&state.db_path)),
        human_id: state.ctx.actor_id.clone(),
        start_profile: std::env::var("WAYPOINT_PROFILE").ok().filter(|name| !name.is_empty()),
    }
}

#[tauri::command]
pub async fn backup_now(state: State<'_, Arc<AppState>>) -> Result<BackupInfo, ErrorBody> {
    let state = state.inner().clone();
    blocking(move || {
        let stamp = chrono::Utc::now().format("%Y-%m-%dT%H-%M-%S").to_string();
        backup::create(&state.store, &backup::backup_dir(&state.db_path), &stamp).map_err(from_core)
    })
    .await
}

// The commands that write or read a file open its dialog here, in the shell: a path the page sent
// would let any script of the page write over any file of the person.

const JSON_FILTER: (&str, &[&str]) = ("JSON", &["json"]);

/// The path the person picked; `None` when they cancel.
fn picked(path: Option<FilePath>) -> Result<Option<PathBuf>, ErrorBody> {
    path.map(|p| p.into_path().map_err(internal)).transpose()
}

/// Exports into a folder the person picks; `None` when they cancel.
#[tauri::command]
pub async fn export_markdown(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    project: Option<String>,
    include_archived: bool,
) -> Result<Option<ExportResult>, ErrorBody> {
    let state = state.inner().clone();
    blocking(move || {
        let Some(directory) = picked(app.dialog().file().blocking_pick_folder())? else {
            return Ok(None);
        };
        let options = waypoint_export::ExportOptions {
            project,
            include_archived,
        };
        waypoint_export::export(&state.ws, &directory, &options)
            .map(Some)
            .map_err(from_core)
    })
    .await
}

/// Writes the portable configuration to a file the person picks; false when they cancel.
#[tauri::command]
pub async fn save_config(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<bool, ErrorBody> {
    let state = state.inner().clone();
    blocking(move || {
        let target = app
            .dialog()
            .file()
            .add_filter(JSON_FILTER.0, JSON_FILTER.1)
            .set_file_name("waypoint.config.json")
            .blocking_save_file();
        let Some(path) = picked(target)? else {
            return Ok(false);
        };
        let file = state.ws.export_config().map_err(from_core)?;
        let text = serde_json::to_string_pretty(&file).map_err(internal)?;
        std::fs::write(&path, text + "\n").map_err(internal)?;
        Ok(true)
    })
    .await
}

/// Reads a `waypoint.config.json` the person picks and merges it; `None` when they cancel.
#[tauri::command]
pub async fn load_config(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<Option<Value>, ErrorBody> {
    let state = state.inner().clone();
    blocking(move || {
        let source = app
            .dialog()
            .file()
            .add_filter(JSON_FILTER.0, JSON_FILTER.1)
            .blocking_pick_file();
        let Some(path) = picked(source)? else {
            return Ok(None);
        };
        let meta = std::fs::metadata(&path).map_err(internal)?;
        if meta.len() > MAX_CONFIG_BYTES {
            return Err(internal("this file is too large for a configuration"));
        }
        let text = std::fs::read_to_string(&path).map_err(internal)?;
        let params: Value = serde_json::from_str(&text).map_err(|e| {
            ErrorBody::new(
                ErrorCode::ValidationFailed,
                format!("not a valid configuration file: {e}"),
            )
        })?;
        waypoint_core::rpc::dispatch(&state.ws, &state.ctx, "import_config", params)
            .map(Some)
            .map_err(from_core)
    })
    .await
}
