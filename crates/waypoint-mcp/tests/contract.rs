// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The published contract of the MCP server, `crates/waypoint-mcp/contract/`, generated from the Rust types.
//!
//! `WAYPOINT_UPDATE_CONTRACT=1 cargo test -p waypoint-mcp --test contract` rewrites it after a deliberate change.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};
use waypoint_api::ErrorBody;
use waypoint_mcp::{PROTOCOL_VERSIONS, prompts, tools};

fn pretty(value: &Value) -> String {
    format!("{}\n", serde_json::to_string_pretty(value).expect("json"))
}

fn contract() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    for tool in tools::tools() {
        let file = json!({
            "name": tool.name,
            "title": tool.title,
            "description": tool.description,
            "readOnly": tool.effect == tools::Effect::Read,
            "destructive": tool.effect == tools::Effect::Destructive,
            "inputSchema": (tool.input)(),
            "outputSchema": (tool.output)(),
        });
        files.insert(format!("tools/{}.json", tool.name), pretty(&file));
    }
    files.insert("error.schema.json".into(), pretty(&tools::schema::<ErrorBody>()));
    files.insert("prompts.json".into(), pretty(&prompts::list()));
    files.insert(
        "server.json".into(),
        pretty(&json!({ "name": "waypoint", "protocolVersions": PROTOCOL_VERSIONS })),
    );
    files
}

#[test]
fn the_published_contract_is_up_to_date() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("contract");
    let files = contract();
    if std::env::var_os("WAYPOINT_UPDATE_CONTRACT").is_some() {
        let _ = std::fs::remove_dir_all(dir.join("tools"));
        for (relative, content) in &files {
            let path = dir.join(relative);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
            std::fs::write(path, content).expect("write");
        }
        return;
    }
    for (relative, content) in &files {
        let actual = std::fs::read_to_string(dir.join(relative))
            .unwrap_or_default()
            .replace("\r\n", "\n");
        assert!(
            actual == *content,
            "crates/waypoint-mcp/contract/{relative} is stale: run `WAYPOINT_UPDATE_CONTRACT=1 cargo test -p waypoint-mcp --test contract`"
        );
    }
    let listed = std::fs::read_dir(dir.join("tools")).expect("tools dir").count();
    assert_eq!(
        listed,
        tools::tools().len(),
        "crates/waypoint-mcp/contract/tools holds a file for a removed tool"
    );
}
