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

/// Each mutation of the door runs its own service call: the entry it writes in the history names it. A
/// line of the table wired to its neighbour (archive for update, remove for add) fails here.
#[test]
fn each_rpc_mutation_runs_its_own_service_call() {
    use serde_json::Value;
    use waypoint_core::rpc;
    let (ws, human) = workspace();
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    let run = |ctx: &waypoint_core::ActorCtx, method: &str, params: Value, kind: &str| -> Value {
        let before = ws.last_activity_id().expect("last");
        let answer = rpc::dispatch(&ws, ctx, method, params).unwrap_or_else(|e| panic!("{method}: {e}"));
        let kinds: Vec<String> = ws
            .activity_since(before, 100)
            .expect("activity")
            .into_iter()
            .map(|event| event.kind)
            .collect();
        assert!(kinds.iter().any(|k| k == kind), "{method} wrote {kinds:?}, not {kind}");
        answer
    };
    run(
        &human,
        "create_project",
        json!({ "key": "DEMO", "name": "Demo" }),
        "project.created",
    );
    run(
        &human,
        "update_project",
        json!({ "id": "DEMO", "patch": { "name": "Demo two" } }),
        "project.updated",
    );
    let milestone = run(
        &human,
        "create_milestone",
        json!({ "project": "DEMO", "name": "First" }),
        "milestone.created",
    );
    let milestone = milestone["id"].as_str().expect("id").to_owned();
    run(
        &human,
        "update_milestone",
        json!({ "id": milestone, "patch": { "goal": "A goal" } }),
        "milestone.updated",
    );
    run(
        &human,
        "archive_milestone",
        json!({ "id": milestone, "archived": true }),
        "milestone.archived",
    );
    run(
        &human,
        "archive_milestone",
        json!({ "id": milestone, "archived": false }),
        "milestone.restored",
    );
    let ticket = json!({ "title": "Work", "description": "Some context", "acceptance_criteria": ["It works"] });
    run(
        &human,
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [ticket, { "title": "Other" }] }),
        "ticket.created",
    );
    run(
        &human,
        "update_ticket",
        json!({ "id": "DEMO-1", "patch": { "title": "Work two" } }),
        "ticket.updated",
    );
    let commented = run(
        &human,
        "add_comment",
        json!({ "key": "DEMO-1", "body": "A note" }),
        "comment.added",
    );
    let comment = commented["comments"][0]["id"].as_str().expect("comment").to_owned();
    run(
        &human,
        "edit_comment",
        json!({ "id": comment, "body": "A better note" }),
        "comment.edited",
    );
    run(&human, "delete_comment", json!({ "id": comment }), "comment.deleted");
    let with_item = run(
        &human,
        "add_checklist_item",
        json!({ "key": "DEMO-1", "kind": "subtask", "text": "Step" }),
        "checklist.added",
    );
    let item = with_item["checklist"]
        .as_array()
        .expect("checklist")
        .iter()
        .find(|i| i["text"] == "Step")
        .expect("item")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    run(
        &human,
        "update_checklist_item",
        json!({ "key": "DEMO-1", "item_id": item, "checked": true }),
        "checklist.checked",
    );
    run(
        &human,
        "remove_checklist_item",
        json!({ "key": "DEMO-1", "item_id": item }),
        "checklist.removed",
    );
    let linked = run(
        &human,
        "add_link",
        json!({ "key": "DEMO-1", "url": "https://git.example.com/demo/1", "kind": "merge_request" }),
        "link.added",
    );
    let link = linked["links"][0]["id"].as_str().expect("link").to_owned();
    run(&human, "remove_link", json!({ "id": link }), "link.removed");
    run(
        &human,
        "add_dependency",
        json!({ "key": "DEMO-2", "depends_on": "DEMO-1" }),
        "dependency.added",
    );
    run(
        &human,
        "remove_dependency",
        json!({ "key": "DEMO-2", "depends_on": "DEMO-1" }),
        "dependency.removed",
    );
    run(
        &human,
        "set_status",
        json!({ "key": "DEMO-1", "status": "ready" }),
        "ticket.status_changed",
    );
    run(&agent, "claim_ticket", json!({ "key": "DEMO-1" }), "ticket.claimed");
    run(&agent, "release_ticket", json!({ "key": "DEMO-1" }), "ticket.released");
    run(
        &human,
        "move_ticket",
        json!({ "key": "DEMO-2", "after": null }),
        "ticket.moved",
    );
    run(&human, "delete_ticket", json!({ "key": "DEMO-2" }), "ticket.deleted");
    run(&human, "restore_ticket", json!({ "key": "DEMO-2" }), "ticket.restored");
    run(
        &human,
        "archive_project",
        json!({ "key": "DEMO", "archived": true }),
        "project.archived",
    );
    run(
        &human,
        "archive_project",
        json!({ "key": "DEMO", "archived": false }),
        "project.restored",
    );
}
