// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Remote profiles: a server address with a session or a personal access token, the sign-in that
//! gets the session, and the bridge that carries MCP from stdio to the `/mcp` endpoint of that server.

use std::io::{BufRead, Write};
use std::time::Duration;

use serde_json::{Value, json};

pub use waypoint_store_sqlite::profiles::{Profile, ProfileKind, check_url, load, update};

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

/// Ends on its server the session of a profile this machine forgets: the file no longer holds it, but
/// the server would honour it for 30 days. A personal access token is left alone: the person revokes
/// it in the settings of the server. `Err` says why the session may still be open.
pub fn sign_out(agent: &ureq::Agent, profile: &Profile) -> Result<(), String> {
    if profile.kind() != ProfileKind::Session {
        return Ok(());
    }
    // A profile saved before the address rules were tight never sends its token in clear.
    check_url(&profile.url)?;
    let response = agent
        .post(format!("{}/api/auth/logout", profile.url))
        .header("Authorization", &format!("Bearer {}", profile.token))
        .send_empty()
        .map_err(|error| format!("the server cannot be reached: {error}"))?;
    match response.status().as_u16() {
        // A 401: the session had already ended.
        200..=299 | 401 => Ok(()),
        status => Err(format!("the server answered HTTP {status}")),
    }
}

fn rpc_error(id: Value, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": message } })
}

/// The requests of a JSON-RPC line, by id: what must get an answer when the server gives none.
enum Requests {
    One(Option<Value>),
    Batch(Vec<Value>),
}

impl Requests {
    /// A notification has no id and gets no answer; a line that is not JSON has none either, and the
    /// server answers its parse error itself.
    fn of(line: &[u8]) -> Requests {
        let id = |message: &Value| message.get("id").cloned();
        match serde_json::from_slice::<Value>(line) {
            Ok(Value::Array(messages)) => Requests::Batch(messages.iter().filter_map(id).collect()),
            Ok(message) => Requests::One(id(&message)),
            Err(_) => Requests::One(None),
        }
    }

    /// The error answer of every request of the line, in the shape of the line: one object, or an
    /// array for a batch. `None` when nothing in it awaits an answer.
    fn failed(&self, message: &str) -> Option<Value> {
        match self {
            Requests::One(id) => id.clone().map(|id| rpc_error(id, message)),
            Requests::Batch(ids) if ids.is_empty() => None,
            Requests::Batch(ids) => Some(Value::Array(
                ids.iter().map(|id| rpc_error(id.clone(), message)).collect(),
            )),
        }
    }
}

/// Forwards each JSON-RPC line to the server and prints its answer on one line; notifications
/// get none. A network or credential failure answers the request with an error, never stops the loop.
/// Lines are read as bytes: one that is not UTF-8 goes to the server, which answers a parse error,
/// rather than end the bridge.
pub fn bridge(
    agent: &ureq::Agent,
    profile: &Profile,
    mut input: impl BufRead,
    mut output: impl Write,
) -> std::io::Result<()> {
    let endpoint = format!("{}/mcp", profile.url);
    let mut line = Vec::new();
    loop {
        line.clear();
        if input.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let message = line.strip_suffix(b"\n").unwrap_or(&line);
        let message = message.strip_suffix(b"\r").unwrap_or(message);
        let requests = Requests::of(message);
        let answer = match agent
            .post(&endpoint)
            .header("Authorization", &format!("Bearer {}", profile.token))
            .header("Accept", "application/json")
            .content_type("application/json")
            .send(message)
        {
            Ok(mut response) => {
                let status = response.status().as_u16();
                // An unreadable body, such as one past the size limit, is no JSON either.
                let body = response.body_mut().read_to_string().unwrap_or_default();
                match status {
                    202 | 204 => None,
                    // A sign-in page of a proxy answers 200 too: its requests still get their own ids.
                    200 => match serde_json::from_str::<Value>(&body) {
                        Ok(answer) => Some(answer),
                        Err(_) => requests.failed("the server sent an answer that is not JSON-RPC"),
                    },
                    401 => requests.failed(match profile.kind() {
                        ProfileKind::Session => {
                            "the session of this profile has ended: sign in again with `waypoint profile add`"
                        }
                        ProfileKind::AgentToken => "the token of this profile is not valid: create a new one",
                    }),
                    _ => requests.failed(&format!("the server answered HTTP {status}")),
                }
            }
            Err(ureq::Error::Timeout(_)) => requests.failed("the server cannot be reached: it did not answer in time"),
            Err(error) => requests.failed(&format!("the server cannot be reached: {error}")),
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

    /// A server that answers each connection with the next of `answers` (status and body), then stops.
    fn serve(answers: Vec<(u16, &'static str)>) -> Profile {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
        let port = listener.local_addr().expect("address").port();
        std::thread::spawn(move || {
            for (status, body) in answers {
                let (mut stream, _) = listener.accept().expect("accept");
                let mut request = Vec::new();
                let mut buffer = [0; 4096];
                // The headers, then as many bytes of body as they announce.
                loop {
                    let read = stream.read(&mut buffer).expect("read");
                    request.extend_from_slice(&buffer[..read]);
                    let text = String::from_utf8_lossy(&request).to_ascii_lowercase();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let length: usize = text
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .map_or(0, |n| n.trim().parse().expect("length"));
                        if request.len() >= end + 4 + length {
                            break;
                        }
                    }
                    if read == 0 {
                        break;
                    }
                }
                let response = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).expect("write");
            }
        });
        Profile {
            url: format!("http://127.0.0.1:{port}"),
            token: "wpt_demo".into(),
        }
    }

    fn run(profile: &Profile, input: &[u8]) -> Vec<Value> {
        let mut output = Vec::new();
        bridge(&agent(Duration::from_secs(5)), profile, input, &mut output).expect("bridge");
        String::from_utf8(output)
            .expect("utf8")
            .lines()
            .map(|line| serde_json::from_str(line).expect("json"))
            .collect()
    }

    /// A sign-in page of a proxy answers 200 with HTML: each request still gets an error with its own
    /// id, the requests of a batch one by one, its notifications none.
    #[test]
    fn an_answer_that_is_not_json_goes_back_to_each_request() {
        let page = "<html>Sign in</html>";
        let profile = serve(vec![(200, page), (200, page), (502, page), (500, page)]);
        let input = concat!(
            "{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n",
            "[{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"},{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"},",
            "{\"jsonrpc\":\"2.0\",\"id\":\"b\",\"method\":\"ping\"}]\n",
            "[{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}]\n",
            "[{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}]\n",
        );
        let answers = run(&profile, input.as_bytes());
        assert_eq!(answers.len(), 3, "{answers:?}");
        assert_eq!(answers[0]["id"], 7);
        assert!(
            answers[0]["error"]["message"]
                .as_str()
                .is_some_and(|m| m.contains("not JSON-RPC"))
        );
        let ids: Vec<&Value> = answers[1].as_array().expect("batch").iter().map(|a| &a["id"]).collect();
        assert_eq!(ids, [&json!(1), &json!("b")]);
        let batch = answers[2].as_array().expect("batch");
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0]["id"], 3);
        assert!(
            batch[0]["error"]["message"]
                .as_str()
                .is_some_and(|m| m.contains("HTTP 502"))
        );
    }

    /// A line that is not UTF-8 goes to the server, which answers its parse error, and the next line is
    /// still served: it does not end the bridge.
    #[test]
    fn a_line_that_is_not_utf8_does_not_end_the_bridge() {
        let profile = serve(vec![
            (
                200,
                "{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32700,\"message\":\"parse error\"}}",
            ),
            (200, "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{}}"),
        ]);
        let mut input = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"\xff\"}\r\n".to_vec();
        input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}");
        let answers = run(&profile, &input);
        assert_eq!(answers.len(), 2, "{answers:?}");
        assert_eq!(answers[0]["error"]["code"], -32700);
        assert_eq!(answers[1]["id"], 2);
    }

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
