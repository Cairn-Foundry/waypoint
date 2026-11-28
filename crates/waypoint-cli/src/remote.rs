// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Remote profiles: a server address and a personal access token, and the bridge that carries MCP
//! from stdio to the `/mcp` endpoint of that server.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;

use serde_json::{Value, json};

/// The profiles file: `WAYPOINT_PROFILES` when set, else `profiles.json` in the data folder.
pub fn profiles_path() -> Option<PathBuf> {
    std::env::var_os("WAYPOINT_PROFILES")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| waypoint_store_sqlite::paths::data_dir().map(|dir| dir.join("profiles.json")))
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

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().http_status_as_error(false).build().into()
}

fn rpc_error(id: Value, message: String) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": message } })
}

/// Forwards each JSON-RPC line to the server and prints its answer on one line; notifications
/// get none. A network or credential failure answers the request with an error, never stops the loop.
pub fn bridge(profile: &Profile, input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    let agent = agent();
    let endpoint = format!("{}/mcp", profile.url);
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let id = serde_json::from_str::<Value>(&line)
            .ok()
            .and_then(|m| m.get("id").cloned());
        let answer = match agent
            .post(&endpoint)
            .header("Authorization", &format!("Bearer {}", profile.token))
            .header("Accept", "application/json")
            .content_type("application/json")
            .send(line.as_str())
        {
            Ok(mut response) => {
                let status = response.status().as_u16();
                let body = response.body_mut().read_to_string().unwrap_or_default();
                match status {
                    202 | 204 => None,
                    200 => Some(
                        serde_json::from_str::<Value>(&body)
                            .unwrap_or_else(|_| rpc_error(json!(null), "invalid answer".into())),
                    ),
                    401 => {
                        id.map(|id| rpc_error(id, "the token of this profile is not valid: create a new one".into()))
                    }
                    _ => id.map(|id| rpc_error(id, format!("the server answered HTTP {status}"))),
                }
            }
            Err(error) => id.map(|id| rpc_error(id, format!("the server cannot be reached: {error}"))),
        };
        if let Some(answer) = answer {
            writeln!(output, "{answer}")?;
            output.flush()?;
        }
    }
    Ok(())
}
