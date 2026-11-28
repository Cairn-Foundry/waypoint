// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The remote profiles of this machine: a name, a server address and a personal access token, kept
//! next to the workspace and shared by the command line and the desktop application.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

/// The profiles file: `WAYPOINT_PROFILES` when set, else `profiles.json` in the data folder.
pub fn profiles_path() -> Option<PathBuf> {
    std::env::var_os("WAYPOINT_PROFILES")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| crate::paths::data_dir().map(|dir| dir.join("profiles.json")))
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Profile {
    pub url: String,
    pub token: String,
}

pub type Profiles = BTreeMap<String, Profile>;

pub fn load() -> Result<Profiles, String> {
    let path = profiles_path().ok_or("cannot find the data folder: set WAYPOINT_PROFILES")?;
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{} is not valid: {e}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Profiles::new()),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

/// Writes the profiles readable by their owner only: they hold tokens.
pub fn save(profiles: &Profiles) -> Result<(), String> {
    let path = profiles_path().ok_or("cannot find the data folder: set WAYPOINT_PROFILES")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(profiles).map_err(|e| e.to_string())? + "\n";
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&path)
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    file.write_all(text.as_bytes()).map_err(|e| e.to_string())
}

pub fn check_url(url: &str) -> Result<String, String> {
    let url = url.trim().trim_end_matches('/');
    let is_local = url.starts_with("http://localhost") || url.starts_with("http://127.0.0.1");
    if url.starts_with("https://") || is_local {
        Ok(url.to_owned())
    } else {
        Err("the server address must be https:// (or http://localhost for a test)".into())
    }
}
