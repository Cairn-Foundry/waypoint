// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Remote profiles: a server address and a personal access token, and the bridge that carries MCP
//! from stdio to the `/mcp` endpoint of that server.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

pub use waypoint_store_sqlite::profiles::{Profile, check_url, load, save};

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
