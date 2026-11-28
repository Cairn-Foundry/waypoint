// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The rpc door, run against a real workspace.

use serde_json::json;
use waypoint_api::ErrorCode;
use waypoint_core::Error;

use super::{code, workspace};

/// Each declared method reaches a service call: with no params it answers or refuses its input, never
/// as an unknown method. A name that is not declared is refused as such.
#[test]
fn the_rpc_door_reaches_every_declared_method() {
    use waypoint_core::rpc;
    let (ws, human) = workspace();
    let is_unknown_method = |error: &Error| matches!(error, Error::Validation(issues) if issues[0].field == "method");
    for method in rpc::methods() {
        if let Err(error) = rpc::dispatch(&ws, &human, method, serde_json::Value::Null) {
            assert!(!is_unknown_method(&error), "{method} has no handler");
        }
    }
    let unknown = rpc::dispatch(&ws, &human, "no_such_method", json!({})).expect_err("unknown");
    assert!(is_unknown_method(&unknown));
    let missing = rpc::dispatch(&ws, &human, "get_ticket", json!({ "key": "DEMO-1" })).expect_err("missing");
    assert_eq!(code(missing), ErrorCode::NotFound);
    let overview = rpc::dispatch(&ws, &human, "overview", serde_json::Value::Null).expect("overview");
    assert!(overview.is_object());
}
