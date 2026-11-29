// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Remote profiles: a server address with a session or a personal access token, the sign-in that
//! gets the session, and the bridge that carries MCP from stdio to the `/mcp` endpoint of that server.

use std::io::{BufRead, Write};
use std::time::Duration;

use serde_json::{Value, json};

pub use waypoint_store_sqlite::profiles::{Profile, ProfileKind, check_url, load, save};

/// The server answers every request within 30 seconds: past that, it is gone, and the MCP client
/// gets an error instead of a call that never returns. The same bounds as the desktop shell.
pub const GLOBAL_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

pub fn agent(global: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(CONNECT_TIMEOUT.min(global)))
        .timeout_global(Some(global))
        .build()
        .into()
}

/// Signs in as the member and returns the session the server gives, the one the application keeps
/// too. The password is sent once and never stored; a refusal carries the words of the server.
pub fn sign_in(agent: &ureq::Agent, url: &str, handle: &str, password: &str) -> Result<String, String> {
    let body = json!({ "handle": handle, "password": password });
    let mut response = agent
        .post(format!("{url}/api/auth/login"))
        .content_type("application/json")
        // A profile keeps the session as a bearer token: the server gives it only to a client that asks.
        .header("X-Waypoint-Session", "token")
        .send(body.to_string())
        .map_err(|error| format!("the server cannot be reached: {error}"))?;
    let status = response.status().as_u16();
    let answer: Value =
        serde_json::from_str(&response.body_mut().read_to_string().unwrap_or_default()).unwrap_or_default();
    if status != 200 {
        return Err(match answer["message"].as_str() {
            Some(message) => format!("the server refused the sign-in: {message}"),
            None => format!("the server answered HTTP {status}"),
        });
    }
    answer["token"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "the server answered without a session".to_owned())
}

fn rpc_error(id: Value, message: String) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": message } })
}

/// Forwards each JSON-RPC line to the server and prints its answer on one line; notifications
/// get none. A network or credential failure answers the request with an error, never stops the loop.
pub fn bridge(
    agent: &ureq::Agent,
    profile: &Profile,
    input: impl BufRead,
    mut output: impl Write,
) -> std::io::Result<()> {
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
                    401 => id.map(|id| {
                        let message = match profile.kind() {
                            ProfileKind::Session => {
                                "the session of this profile has ended: sign in again with `waypoint profile add`"
                            }
                            ProfileKind::AgentToken => "the token of this profile is not valid: create a new one",
                        };
                        rpc_error(id, message.into())
                    }),
                    _ => id.map(|id| rpc_error(id, format!("the server answered HTTP {status}"))),
                }
            }
            Err(ureq::Error::Timeout(_)) => {
                id.map(|id| rpc_error(id, "the server cannot be reached: it did not answer in time".into()))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A server that takes the connection and never answers must not hold the client: the request
    /// gets an error within the timeout and the next one is still served.
    #[test]
    fn a_silent_server_answers_with_an_error_and_the_loop_goes_on() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
        let port = listener.local_addr().expect("address").port();
        let _held = std::thread::spawn(move || {
            let mut open = Vec::new();
            for stream in listener.incoming().take(2) {
                open.push(stream.expect("accept"));
            }
            std::thread::sleep(Duration::from_secs(3));
        });
        let profile = Profile {
            url: format!("http://127.0.0.1:{port}"),
            token: "wpt_demo".into(),
        };
        let input =
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n";
        let mut output = Vec::new();
        let started = std::time::Instant::now();
        bridge(
            &agent(Duration::from_millis(300)),
            &profile,
            input.as_bytes(),
            &mut output,
        )
        .expect("bridge");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "the timeout held: {:?}",
            started.elapsed()
        );
        let answers: Vec<Value> = String::from_utf8(output)
            .expect("utf8")
            .lines()
            .map(|line| serde_json::from_str(line).expect("json"))
            .collect();
        assert_eq!(answers.len(), 2);
        for (answer, id) in answers.iter().zip([1, 2]) {
            assert_eq!(answer["id"], id);
            assert!(
                answer["error"]["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("cannot be reached")),
                "{answer}"
            );
        }
    }
}
