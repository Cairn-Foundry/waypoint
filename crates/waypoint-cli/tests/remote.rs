// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! `waypoint profile` and `waypoint mcp --profile` against a real server on this machine. Every name
//! and value is invented.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;

use serde_json::{Value, json};
use waypoint_core::Workspace;
use waypoint_server::auth::AuthStore;
use waypoint_server::{AppState, Config, router};
use waypoint_store_sqlite::SqliteStore;

const PASSWORD: &str = "a long enough secret";

/// A server with one member, Sam, and a personal access token of theirs.
struct Server {
    dir: tempfile::TempDir,
    ws: Workspace,
    token: String,
    url: String,
    _runtime: tokio::runtime::Runtime,
}

impl Server {
    fn start() -> Self {
        let dir = tempfile::tempdir().expect("dir");
        let ws = Workspace::new(Arc::new(
            SqliteStore::open(&dir.path().join("server.db")).expect("store"),
        ));
        ws.seed("en").expect("seed");
        let auth = Arc::new(AuthStore::open(&dir.path().join("auth.db")).expect("auth"));
        let sam = ws.create_human("sam", "Sam Example").expect("member");
        auth.add_user(&sam.id, "sam", PASSWORD, false).expect("user");
        let (_, token) = auth.create_token(&sam.id, "agent").expect("token");
        let state = AppState::new(
            ws.clone(),
            auth,
            Config {
                web_dir: None,
                public_url: None,
            },
        );
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .expect("listen");
        let url = format!("http://127.0.0.1:{}", listener.local_addr().expect("address").port());
        runtime.spawn(async move { axum::serve(listener, router(state)).await });
        Server {
            dir,
            ws,
            token,
            url,
            _runtime: runtime,
        }
    }

    fn profiles(&self) -> PathBuf {
        self.dir.path().join("profiles.json")
    }

    fn waypoint(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_waypoint"));
        command
            .env("WAYPOINT_PROFILES", self.profiles())
            .env("WAYPOINT_DB", self.dir.path().join("local.db"))
            .env_remove("WAYPOINT_TOKEN")
            .env_remove("WAYPOINT_PASSWORD");
        command
    }

    fn list(&self) -> String {
        let listed = self.waypoint().args(["profile", "list"]).output().expect("list");
        String::from_utf8_lossy(&listed.stdout).into_owned()
    }

    /// Captures a ticket through `waypoint mcp --profile team`, the way an MCP client would.
    fn capture_through_mcp(&self, title: &str) -> Value {
        let mut child = self
            .waypoint()
            .args(["mcp", "--profile", "team"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn");
        let mut input = child.stdin.take().expect("stdin");
        let mut output = BufReader::new(child.stdout.take().expect("stdout"));
        let mut send = |message: Value| {
            writeln!(input, "{message}").expect("write");
            input.flush().expect("flush");
        };
        send(
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "clientInfo": { "name": "demo-agent" } } }),
        );
        send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        send(
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "capture", "arguments": { "title": title } } }),
        );
        let mut read = || {
            let mut line = String::new();
            output.read_line(&mut line).expect("read");
            serde_json::from_str::<Value>(&line).expect("json")
        };
        assert_eq!(read()["id"], 1);
        let captured = read();
        assert_eq!(captured["id"], 2, "the notification got no answer");
        let _ = child.kill();
        let _ = child.wait();
        captured
    }
}

#[test]
fn a_token_profile_bridges_mcp_to_the_server_as_its_member() {
    let server = Server::start();
    let added = server
        .waypoint()
        .args(["profile", "add", "team", &server.url])
        .env("WAYPOINT_TOKEN", &server.token)
        .output()
        .expect("profile add");
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(server.profiles()).expect("file").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let listed = server.list();
    assert!(
        listed.contains("team") && listed.contains("agent token") && !listed.contains("wpt_"),
        "the list shows the kind, never a token: {listed}"
    );

    let captured = server.capture_through_mcp("From afar");
    assert_eq!(captured["result"]["isError"], false, "{captured}");
    assert_eq!(
        server.ws.get_ticket("INBOX-1").expect("ticket").created_by.handle,
        "sam"
    );
}

#[test]
fn a_profile_signed_in_with_a_password_keeps_the_session_and_serves_mcp() {
    let server = Server::start();
    let added = server
        .waypoint()
        .args(["profile", "add", "team", &server.url, "--handle", "sam"])
        .env("WAYPOINT_PASSWORD", PASSWORD)
        .output()
        .expect("profile add");
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    let saved = std::fs::read_to_string(server.profiles()).expect("profiles");
    assert!(saved.contains("wps_"), "the session is kept: {saved}");
    assert!(!saved.contains(PASSWORD), "the password is never stored");
    let listed = server.list();
    assert!(
        listed.contains("team") && listed.contains("session") && !listed.contains("wps_"),
        "{listed}"
    );

    let captured = server.capture_through_mcp("Signed in");
    assert_eq!(captured["result"]["isError"], false, "{captured}");
    assert_eq!(
        server.ws.get_ticket("INBOX-1").expect("ticket").created_by.handle,
        "sam"
    );
}

/// A profile the application saves while `profile add` waits for the password is kept: the command
/// reads the file again when it saves.
#[test]
fn a_profile_saved_during_the_password_prompt_is_kept() {
    let server = Server::start();
    let mut child = server
        .waypoint()
        .args(["profile", "add", "team", &server.url, "--handle", "sam"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    // The command has started and waits on its standard input.
    std::thread::sleep(std::time::Duration::from_millis(500));
    let other = json!({ "other": { "url": "https://waypoint.example.com", "token": "wpt_other" } });
    std::fs::write(server.profiles(), other.to_string()).expect("profiles");
    writeln!(child.stdin.take().expect("stdin"), "{PASSWORD}").expect("write");
    let added = child.wait_with_output().expect("profile add");
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(server.profiles()).expect("read")).expect("json");
    assert_eq!(saved["other"]["token"], "wpt_other", "{saved}");
    assert!(
        saved["team"]["token"].as_str().is_some_and(|t| t.starts_with("wps_")),
        "{saved}"
    );
}

/// The HTTP status the server gives to `secret` on a route that needs a credential.
fn status_of(server: &Server, secret: &str) -> u16 {
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
    agent
        .get(format!("{}/api/auth/me", server.url))
        .header("Authorization", &format!("Bearer {secret}"))
        .call()
        .expect("me")
        .status()
        .as_u16()
}

fn session_of(server: &Server) -> String {
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(server.profiles()).expect("read")).expect("json");
    saved["team"]["token"].as_str().expect("token").to_owned()
}

/// A session profile replaced or removed ends its session on the server, which would honour it for
/// 30 days; a server out of reach only warns, the profile still goes.
#[test]
fn a_session_profile_replaced_or_removed_signs_out() {
    let server = Server::start();
    let add = || {
        let added = server
            .waypoint()
            .args(["profile", "add", "team", &server.url, "--handle", "sam"])
            .env("WAYPOINT_PASSWORD", PASSWORD)
            .output()
            .expect("profile add");
        assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    };
    add();
    let first = session_of(&server);
    assert_eq!(status_of(&server, &first), 200);
    add();
    let second = session_of(&server);
    assert_eq!(status_of(&server, &first), 401, "the replaced session has ended");
    assert_eq!(status_of(&server, &second), 200);
    let removed = server
        .waypoint()
        .args(["profile", "remove", "team"])
        .output()
        .expect("remove");
    assert!(removed.status.success(), "{}", String::from_utf8_lossy(&removed.stderr));
    assert_eq!(status_of(&server, &second), 401, "the removed session has ended");

    // A server gone: the profile is removed all the same, with a warning.
    let gone = json!({ "team": { "url": "http://127.0.0.1:9", "token": "wps_demo" } });
    std::fs::write(server.profiles(), gone.to_string()).expect("profiles");
    let removed = server
        .waypoint()
        .args(["profile", "remove", "team"])
        .output()
        .expect("remove");
    assert!(removed.status.success(), "{}", String::from_utf8_lossy(&removed.stderr));
    let stderr = String::from_utf8_lossy(&removed.stderr);
    assert!(stderr.contains("could not end"), "{stderr}");
    assert!(!server.list().contains("team"));
}

#[test]
fn a_wrong_password_saves_nothing() {
    let server = Server::start();
    let mut child = server
        .waypoint()
        .args(["profile", "add", "team", &server.url, "--handle", "sam"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    writeln!(child.stdin.take().expect("stdin"), "not the password").expect("write");
    let refused = child.wait_with_output().expect("profile add");
    assert!(!refused.status.success());
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(stderr.contains("refused"), "{stderr}");
    assert!(
        !stderr.contains("not the password"),
        "the password is never echoed: {stderr}"
    );
    assert!(!server.profiles().exists(), "nothing is saved");

    let without_handle = server
        .waypoint()
        .args(["profile", "add", "team", &server.url, "--handle"])
        .output()
        .expect("profile add");
    assert_eq!(without_handle.status.code(), Some(2));
}
