// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Where the workspace lives: the data folder of the application, the same for the app and the CLI.

use std::ffi::OsString;
use std::path::PathBuf;

/// The identifier of the application, also the name of its data folder.
pub const APP_ID: &str = "com.bonneton-dev.cairn-foundry.waypoint";
pub const DB_FILE: &str = "waypoint.db";

/// The data folder of the application, as Tauri resolves it on each system.
pub fn data_dir() -> Option<PathBuf> {
    data_dir_from(|name| std::env::var_os(name))
}

fn data_dir_from(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    // A relative base would resolve against the folder each program starts in: the application and
    // `waypoint mcp` would each open a workspace of their own. Tauri ignores such a value, so does this.
    let env = |name: &str| var(name).map(PathBuf::from).filter(|path| path.is_absolute());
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

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::{APP_ID, data_dir_from};

    #[cfg(unix)]
    #[test]
    fn a_relative_base_is_ignored() {
        let with = |pairs: &'static [(&'static str, &'static str)]| {
            data_dir_from(move |name| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| OsString::from(v)))
        };
        let home = if cfg!(target_os = "macos") {
            "/home/sam/Library/Application Support"
        } else {
            "/home/sam/.local/share"
        };
        let expected = Some(std::path::Path::new(home).join(APP_ID));
        assert_eq!(with(&[("XDG_DATA_HOME", "data"), ("HOME", "/home/sam")]), expected);
        assert_eq!(with(&[("HOME", "relative/home")]), None);
        assert_eq!(with(&[("HOME", "")]), None);
    }
}
