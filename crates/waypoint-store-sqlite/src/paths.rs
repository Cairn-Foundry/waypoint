// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Where the workspace lives: the data folder of the application, the same for the app and the CLI.

use std::path::PathBuf;

/// The identifier of the application, also the name of its data folder.
pub const APP_ID: &str = "com.bonneton-dev.cairn-foundry.waypoint";
pub const DB_FILE: &str = "waypoint.db";

/// The data folder of the application, as Tauri resolves it on each system.
pub fn data_dir() -> Option<PathBuf> {
    let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        env("HOME").map(|home| home.join("Library/Application Support"))
    } else if cfg!(windows) {
        env("APPDATA")
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|home| home.join(".local/share")))
    };
    base.map(|base| base.join(APP_ID))
}

/// The workspace file: `WAYPOINT_DB` when set, else `waypoint.db` in the data folder.
pub fn database_path() -> Option<PathBuf> {
    std::env::var_os("WAYPOINT_DB")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| data_dir().map(|dir| dir.join(DB_FILE)))
}
