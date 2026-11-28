// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A development bridge: the `rpc` door of the core over local HTTP, so the front can be driven in a
//! plain browser (`pnpm web:dev` plus `apps/desktop/scripts/dev-bridge.js`) and checked with a
//! browser automation tool. Listens on 127.0.0.1 only and acts as the local human. Never shipped.
//!
//! `cargo run -p waypoint-store-sqlite --example rpc_bridge -- <database> [port=8471]`

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use waypoint_core::Workspace;
use waypoint_store_sqlite::SqliteStore;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next().map(PathBuf::from) else {
        eprintln!("usage: rpc_bridge <database> [port]");
        std::process::exit(2);
    };
    let port: u16 = args.next().and_then(|p| p.parse().ok()).unwrap_or(8471);
    let ws = Workspace::new(Arc::new(SqliteStore::open(&path).expect("open the workspace")));
    ws.initialize("en", "Sam Example").expect("initialize");
    let ctx = ws.human_ctx().expect("human");
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
    println!(
        "rpc bridge on http://127.0.0.1:{port}/rpc/<method> for {}",
        path.display()
    );
    for stream in listener.incoming().flatten() {
        let mut reader = BufReader::new(stream.try_clone().expect("clone"));
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).is_err() {
            continue;
        }
        let mut length = 0usize;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() || line == "\r\n" || line.is_empty() {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0; length.min(8 * 1024 * 1024)];
        let _ = reader.read_exact(&mut body);
        let method = request_line
            .split_whitespace()
            .nth(1)
            .unwrap_or("")
            .trim_start_matches("/rpc/")
            .to_owned();
        let (status, answer) = if request_line.starts_with("OPTIONS") {
            ("204 No Content", String::new())
        } else {
            let params: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            match waypoint_core::rpc::dispatch(&ws, &ctx, &method, params) {
                Ok(value) => ("200 OK", value.to_string()),
                Err(error) => (
                    "422 Unprocessable Entity",
                    serde_json::to_string(&error.body()).unwrap_or_default(),
                ),
            }
        };
        let mut out = stream;
        let _ = write!(
            out,
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: http://localhost:5183\r\nAccess-Control-Allow-Headers: content-type\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
            answer.len()
        );
    }
}
