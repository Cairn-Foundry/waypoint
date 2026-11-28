// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! `waypoint mcp --profile` against a real server on this machine. Every name and value is invented.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;

use serde_json::{Value, json};
use waypoint_core::Workspace;
use waypoint_server::auth::AuthStore;
use waypoint_server::{AppState, Config, router};
use waypoint_store_sqlite::SqliteStore;

#[test]
fn a_profile_bridges_mcp_to_the_server_as_its_member() {
    let dir = tempfile::tempdir().expect("dir");
    let ws = Workspace::new(Arc::new(
        SqliteStore::open(&dir.path().join("server.db")).expect("store"),
    ));
    ws.seed("en").expect("seed");
    let auth = Arc::new(AuthStore::open(&dir.path().join("auth.db")).expect("auth"));
    let sam = ws.create_human("sam", "Sam Example").expect("member");
    auth.add_user(&sam.id, "sam", "a long enough secret", false)
        .expect("user");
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
    let address = listener.local_addr().expect("address");
    runtime.spawn(async move { axum::serve(listener, router(state)).await });

    let profiles = dir.path().join("profiles.json");
    let waypoint = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_waypoint"));
        command
            .env("WAYPOINT_PROFILES", &profiles)
            .env("WAYPOINT_DB", dir.path().join("local.db"));
        command
    };
    let added = waypoint()
        .args([
            "profile",
            "add",
            "team",
            &format!("http://127.0.0.1:{}", address.port()),
        ])
        .env("WAYPOINT_TOKEN", &token)
        .output()
        .expect("profile add");
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&profiles).expect("file").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let listed = waypoint().args(["profile", "list"]).output().expect("list");
    let listed = String::from_utf8_lossy(&listed.stdout);
    assert!(
        listed.contains("team") && !listed.contains("wpt_"),
        "the list never shows a token: {listed}"
    );

    let mut child = waypoint()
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
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "capture", "arguments": { "title": "From afar" } } }),
    );
    let mut read = || {
        let mut line = String::new();
        output.read_line(&mut line).expect("read");
        serde_json::from_str::<Value>(&line).expect("json")
    };
    assert_eq!(read()["id"], 1);
    let captured = read();
    assert_eq!(captured["id"], 2, "the notification got no answer");
    assert_eq!(captured["result"]["isError"], false, "{captured}");
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(ws.get_ticket("INBOX-1").expect("ticket").created_by.handle, "sam");
}
