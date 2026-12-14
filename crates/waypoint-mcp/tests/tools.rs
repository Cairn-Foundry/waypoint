// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Contract tests of every tool, through the JSON-RPC handler. Every name and value here is invented.

use std::sync::Arc;

use serde_json::{Value, json};
use waypoint_core::Workspace;
use waypoint_mcp::Server;
use waypoint_store_sqlite::SqliteStore;

struct Session {
    server: Server,
    ws: Workspace,
    next: u64,
}

impl Session {
    fn new(client: &str) -> Self {
        let ws = Workspace::new(Arc::new(SqliteStore::in_memory().expect("store")));
        ws.initialize("en", "Sam Example").expect("init");
        let mut session = Session {
            server: Server::new(ws.clone(), None),
            ws,
            next: 0,
        };
        let init = session.rpc("initialize", json!({ "protocolVersion": "2025-06-18", "clientInfo": { "name": client, "version": "1" }, "capabilities": {} }));
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert!(
            session
                .server
                .handle(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
                .is_none()
        );
        session
    }

    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        self.server
            .handle(json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params }))
            .expect("answer")
    }

    /// Calls a tool and returns its structured content, asserting it succeeded.
    fn ok(&mut self, name: &str, arguments: Value) -> Value {
        let answer = self.rpc("tools/call", json!({ "name": name, "arguments": arguments }));
        let result = &answer["result"];
        assert_eq!(result["isError"], false, "{name} failed: {answer}");
        assert!(result["content"][0]["text"].as_str().is_some_and(|t| !t.is_empty()));
        result["structuredContent"].clone()
    }

    /// Calls a tool expected to fail and returns its error body.
    fn err(&mut self, name: &str, arguments: Value) -> Value {
        let answer = self.rpc("tools/call", json!({ "name": name, "arguments": arguments }));
        assert_eq!(answer["result"]["isError"], true, "{name} should fail: {answer}");
        answer["result"]["structuredContent"].clone()
    }
}

fn demo(session: &mut Session) {
    session.ok(
        "create_project",
        json!({ "key": "DEMO", "name": "Demo Kitchen", "repositories": [{ "name": "demo-game", "remote_url": "https://git.example.com/demo/game.git", "local_path": "/tmp/demo-game" }] }),
    );
    // A label is the work of a person: the agent only names it.
    let human = session.ws.human_ctx().expect("human");
    let gameplay = waypoint_api::NewLabel {
        project: Some("DEMO".into()),
        name: "gameplay".into(),
        color: None,
    };
    session.ws.create_label(&human, gameplay).expect("label");
}

#[test]
fn negotiates_the_protocol_and_lists_tools_and_prompts() {
    let mut session = Session::new("demo-client");
    let older = session.rpc(
        "initialize",
        json!({ "protocolVersion": "2024-11-05", "clientInfo": { "name": "demo-client" } }),
    );
    assert_eq!(older["result"]["protocolVersion"], "2024-11-05");
    let unknown = session.rpc("initialize", json!({ "protocolVersion": "1999-01-01" }));
    assert_eq!(unknown["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(session.rpc("ping", json!({}))["result"], json!({}));
    let tools = session.rpc("tools/list", json!({}));
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|t| t["name"].as_str().expect("name"))
        .collect();
    // Only a person deletes or reshapes the configuration, from the application.
    for name in &names {
        for word in [
            "delete",
            "remove",
            "trash",
            "purge",
            "empty",
            "archive",
            "status_create",
            "field",
        ] {
            assert!(!name.contains(word), "the MCP must not expose `{name}`");
        }
    }
    assert_eq!(
        names,
        [
            "get_overview",
            "get_configuration",
            "list_projects",
            "get_project",
            "list_tickets",
            "get_ticket",
            "capture",
            "create_project",
            "create_milestone",
            "create_tickets",
            "update_ticket",
            "set_status",
            "claim_ticket",
            "release_ticket",
            "add_comment",
            "set_checklist_item",
            "add_link"
        ]
    );
    assert!(
        !names.iter().any(|n| n.contains("delete")),
        "nothing is deleted through MCP"
    );
    for tool in tools["result"]["tools"].as_array().expect("tools") {
        assert_eq!(tool["inputSchema"]["type"], "object", "{}", tool["name"]);
        assert!(tool["description"].as_str().expect("description").len() > 40);
    }
    let prompts = session.rpc("prompts/list", json!({}));
    assert_eq!(prompts["result"]["prompts"].as_array().expect("prompts").len(), 2);
    let prompt = session.rpc(
        "prompts/get",
        json!({ "name": "breakdown_project", "arguments": { "project": "DEMO", "idea": "A cooking game" } }),
    );
    let text = prompt["result"]["messages"][0]["content"]["text"]
        .as_str()
        .expect("text");
    assert!(text.contains("get_configuration") && text.contains("create_tickets") && text.contains("#n"));
    let missing = session.rpc("prompts/get", json!({ "name": "refine_ticket", "arguments": {} }));
    assert_eq!(missing["error"]["code"], -32602);
    assert_eq!(session.rpc("nope", json!({}))["error"]["code"], -32601);
    assert_eq!(
        session.rpc("tools/call", json!({ "name": "delete_ticket", "arguments": {} }))["error"]["code"],
        -32602
    );
}

#[test]
fn breaks_a_project_down_in_one_call() {
    let mut session = Session::new("demo-agent");
    demo(&mut session);
    for (name, goal) in [("First cut", "Serve one table"), ("Second cut", "Serve a full room")] {
        let milestone = session.ok(
            "create_milestone",
            json!({ "project": "DEMO", "name": name, "goal": goal }),
        );
        assert_eq!(milestone["project"], "DEMO");
    }
    let tickets: Vec<Value> = (1..=10)
        .map(|n| {
            let milestone = if n <= 5 { "First cut" } else { "Second cut" };
            let depends: Vec<String> = if n > 1 { vec![format!("#{}", n - 1)] } else { vec![] };
            json!({
                "title": format!("Step {n}"),
                "description": "Context and expected behavior.",
                "milestone": milestone,
                "acceptance_criteria": [format!("Step {n} works")],
                "depends_on": depends,
            })
        })
        .collect();
    let created = session.ok("create_tickets", json!({ "project": "DEMO", "tickets": tickets }));
    let created = created["tickets"].as_array().expect("tickets");
    assert_eq!(created.len(), 10);
    assert_eq!(created[0]["key"], "DEMO-1");
    assert_eq!(created[9]["depends_on"], json!(["DEMO-9"]));
    assert!(created.iter().all(|t| t["category"] == "draft"));
    let project = session.ok("get_project", json!({ "key": "DEMO" }));
    assert_eq!(project["milestones"].as_array().expect("milestones").len(), 2);
    assert_eq!(project["project"]["counts"]["draft"], 10);
    let blocked = session.ok("list_tickets", json!({ "project": "DEMO", "blocked": true }));
    assert_eq!(blocked["total"], 9);
    let page = session.ok("list_tickets", json!({ "project": "DEMO", "limit": 4 }));
    assert_eq!(page["tickets"].as_array().expect("page").len(), 4);
    let next = session.ok(
        "list_tickets",
        json!({ "project": "DEMO", "limit": 4, "cursor": page["next_cursor"] }),
    );
    assert_eq!(next["tickets"][0]["key"], "DEMO-5");
}

/// Only a tool that adds without changing what exists says it is not destructive.
#[test]
fn the_annotations_tell_additive_from_destructive_writes() {
    let mut session = Session::new("demo-agent");
    let tools = session.rpc("tools/list", json!({}));
    for tool in tools["result"]["tools"].as_array().expect("tools") {
        let name = tool["name"].as_str().expect("name");
        let annotations = &tool["annotations"];
        let is_read_only = name.starts_with("get_") || name.starts_with("list_");
        let is_additive = name == "capture" || name.starts_with("create_") || name.starts_with("add_");
        assert_eq!(annotations["readOnlyHint"], is_read_only, "{name}");
        assert_eq!(annotations["destructiveHint"], !is_read_only && !is_additive, "{name}");
    }
}

/// On a patch, `null` clears and absent leaves unchanged: a schema default of `null` would have a
/// client that fills in defaults clear the milestone on every update.
#[test]
fn a_field_that_null_clears_has_no_default() {
    let schema = waypoint_mcp::tools::input_schema::<waypoint_mcp::tools::UpdateTicketParams>();
    for field in ["milestone", "repository", "blocked_reason"] {
        let property = &schema["properties"][field];
        assert!(property.is_object(), "{field}: {schema}");
        assert!(property.get("default").is_none(), "{field}: {property}");
    }
}

/// A ticket of an archived project still names its milestone, never its id.
#[test]
fn a_ticket_of_an_archived_project_names_its_milestone() {
    let mut session = Session::new("demo-agent");
    demo(&mut session);
    session.ok(
        "create_milestone",
        json!({ "project": "DEMO", "name": "First cut", "goal": "Serve one table" }),
    );
    session.ok(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "Order queue", "milestone": "First cut" }] }),
    );
    let me = session.ws.human_ctx().expect("human");
    session.ws.archive_project(&me, "DEMO", true).expect("archive");
    let ticket = session.ok("get_ticket", json!({ "key": "DEMO-1" }));
    assert_eq!(ticket["milestone"], "First cut", "{ticket}");
}

#[test]
fn the_dor_refusal_names_the_missing_rule() {
    let mut session = Session::new("demo-agent");
    demo(&mut session);
    session.ok(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "No criteria", "description": "Context." }] }),
    );
    let error = session.err("set_status", json!({ "key": "DEMO-1", "status": "ready" }));
    assert_eq!(error["code"], "dor_not_met");
    assert_eq!(error["rules"], json!(["acceptance_criterion"]));
    let ticket = session.ok(
        "update_ticket",
        json!({ "key": "DEMO-1", "add_acceptance_criteria": ["Shows the queue"] }),
    );
    assert_eq!(ticket["acceptance_criteria"][0]["text"], "Shows the queue");
    assert_eq!(ticket["dor"]["is_met"], true);
    let ready = session.ok("set_status", json!({ "key": "DEMO-1", "status": "Ready" }));
    assert_eq!(ready["category"], "ready");
}

#[test]
fn an_unknown_field_is_refused_not_ignored() {
    let mut session = Session::new("demo-agent");
    demo(&mut session);
    let typo = session.err(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "Typo", "dependencies": ["DEMO-9"] }] }),
    );
    assert_eq!(typo["code"], "validation_failed");
    assert_eq!(typo["fields"][0]["field"], "tickets[0].dependencies", "{typo}");
    session.ok(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "Kept", "labels": ["gameplay"] }] }),
    );
    let update = session.err("update_ticket", json!({ "key": "DEMO-1", "labels": ["x"] }));
    assert_eq!(update["fields"][0]["field"], "labels", "{update}");
    let capture = session.err("capture", json!({ "title": "Idea", "projet": "DEMO" }));
    assert_eq!(capture["fields"][0]["field"], "projet", "{capture}");
    // The refusal names the accepted fields, for a client that called without the schema.
    let wrong_name = session.err("get_ticket", json!({ "ticket": "DEMO-1" }));
    assert_eq!(wrong_name["fields"][0]["field"], "ticket", "{wrong_name}");
    assert_eq!(
        wrong_name["fields"][0]["message"], "unknown field; accepted fields: key",
        "{wrong_name}"
    );
    let tools = session.rpc("tools/list", json!({}));
    let capture_tool = tools["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .find(|t| t["name"] == "capture")
        .expect("capture")
        .clone();
    assert_eq!(capture_tool["inputSchema"]["additionalProperties"], false);
}

#[test]
fn arguments_by_position_are_refused() {
    let mut session = Session::new("demo-agent");
    demo(&mut session);
    session.ok(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "Kept" }] }),
    );
    let positional = session.err("add_comment", json!(["DEMO-1", "positional"]));
    assert_eq!(positional["code"], "validation_failed");
    assert_eq!(positional["fields"][0]["field"], "arguments", "{positional}");
    let nested = session.err("create_tickets", json!({ "project": "DEMO", "tickets": [["Guessed"]] }));
    assert_eq!(nested["fields"][0]["field"], "tickets[0]", "{nested}");
    assert!(
        session.ok("get_ticket", json!({ "key": "DEMO-1" }))["comments"]
            .as_array()
            .expect("comments")
            .is_empty()
    );
}

#[test]
fn the_configuration_names_the_project_of_a_label_by_its_key() {
    let mut session = Session::new("demo-agent");
    demo(&mut session);
    let config = session.ok("get_configuration", json!({}));
    let labels = config["labels"].as_array().expect("labels");
    let gameplay = labels.iter().find(|l| l["name"] == "gameplay").expect("gameplay");
    assert_eq!(gameplay["project"], "DEMO", "{gameplay}");
    assert!(gameplay.get("project_id").is_none() && gameplay.get("id").is_none());
}

#[test]
fn a_refused_update_changes_nothing() {
    let mut session = Session::new("demo-agent");
    demo(&mut session);
    session.ok(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "Before", "description": "Context." }] }),
    );
    session.err(
        "update_ticket",
        json!({ "key": "DEMO-1", "title": "After", "add_acceptance_criteria": ["Works", ""] }),
    );
    let ticket = session.ok("get_ticket", json!({ "key": "DEMO-1" }));
    assert_eq!(ticket["title"], "Before");
    assert_eq!(ticket["acceptance_criteria"], json!([]));
}

#[test]
fn an_agent_reads_takes_comments_checks_links_and_moves_a_ticket() {
    let mut session = Session::new("demo-agent");
    demo(&mut session);
    session.ok(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [
            { "title": "Order queue", "description": "Context.", "acceptance_criteria": ["Orders in order"], "status": "ready", "labels": ["gameplay"] },
            { "title": "Save game", "description": "Context.", "acceptance_criteria": ["Saved"], "status": "ready", "depends_on": ["#1"] },
            { "title": "Draft idea" }
        ] }),
    );
    let overview = session.ok("get_overview", json!({}));
    assert_eq!(
        overview["ready"].as_array().expect("ready").len(),
        1,
        "the blocked one is not offered"
    );
    let ticket = session.ok("get_ticket", json!({ "key": "DEMO-1" }));
    assert_eq!(ticket["repository"]["local_path"], "/tmp/demo-game");
    assert_eq!(ticket["labels"], json!(["gameplay"]));
    assert_eq!(
        session.err("claim_ticket", json!({ "key": "DEMO-2" }))["code"],
        "blocked"
    );
    assert_eq!(
        session.err("claim_ticket", json!({ "key": "DEMO-3" }))["code"],
        "not_ready"
    );
    let claimed = session.ok("claim_ticket", json!({ "key": "DEMO-1" }));
    assert_eq!(claimed["category"], "in_progress");
    assert_eq!(claimed["assignees"], json!(["demo-agent"]));
    assert_eq!(
        session.err("claim_ticket", json!({ "key": "DEMO-1" }))["code"],
        "already_claimed"
    );
    let item = claimed["acceptance_criteria"][0]["id"].as_str().expect("id").to_owned();
    let checked = session.ok(
        "set_checklist_item",
        json!({ "key": "DEMO-1", "item_id": item, "checked": true }),
    );
    assert_eq!(checked["acceptance_criteria"][0]["checked"], true);
    let commented = session.ok("add_comment", json!({ "key": "DEMO-1", "body": "Queue model done." }));
    assert_eq!(commented["comments"][0]["author"], "demo-agent");
    assert_eq!(commented["comments"][0]["author_kind"], "agent");
    let linked = session.ok("add_link", json!({ "key": "DEMO-1", "url": "https://git.example.com/demo/game/merge_requests/1", "kind": "merge_request", "title": "MR 1" }));
    assert_eq!(linked["links"][0]["kind"], "merge_request");
    // Without a kind, the URL tells it.
    let inferred = session.ok(
        "add_link",
        json!({ "key": "DEMO-1", "url": "https://github.com/demo/game/pull/7" }),
    );
    let kind_of = |url: &str| {
        inferred["links"]
            .as_array()
            .expect("links")
            .iter()
            .find(|link| link["url"] == url)
            .map(|link| link["kind"].clone())
    };
    assert_eq!(
        kind_of("https://github.com/demo/game/pull/7"),
        Some(json!("merge_request"))
    );
    let other = session.ok(
        "add_link",
        json!({ "key": "DEMO-1", "url": "https://docs.example.com/spec" }),
    );
    let other_kind = other["links"]
        .as_array()
        .expect("links")
        .iter()
        .find(|link| link["url"] == "https://docs.example.com/spec")
        .map(|link| link["kind"].clone());
    assert_eq!(other_kind, Some(json!("other")));
    assert_eq!(
        session.err(
            "add_link",
            json!({ "key": "DEMO-1", "url": "javascript:alert(1)", "kind": "other" })
        )["code"],
        "validation_failed"
    );
    let review = session.ok("set_status", json!({ "key": "DEMO-1", "status": "In review" }));
    assert_eq!(review["status"], "In review");
    let done = session.ok("set_status", json!({ "key": "DEMO-1", "status": "done" }));
    assert_eq!(done["category"], "done");
    assert_eq!(
        session.ok("get_ticket", json!({ "key": "DEMO-2" }))["is_blocked"],
        false
    );
    session.ok("claim_ticket", json!({ "key": "DEMO-2" }));
    let released = session.ok(
        "release_ticket",
        json!({ "key": "DEMO-2", "reason": "Needs a design first" }),
    );
    assert_eq!(released["category"], "ready");
    assert_eq!(released["assignees"], json!([]));
    let cancel = session.err("set_status", json!({ "key": "DEMO-3", "status": "cancelled" }));
    assert_eq!(cancel["code"], "validation_failed");
    session.ok(
        "set_status",
        json!({ "key": "DEMO-3", "status": "cancelled", "reason": "Out of scope" }),
    );
}

#[test]
fn captures_and_reads_the_configuration_and_projects() {
    let mut session = Session::new("demo-script");
    demo(&mut session);
    let captured = session.ok("capture", json!({ "title": "Night mode #DEMO" }));
    assert_eq!(captured["key"], "DEMO-1");
    assert_eq!(captured["category"], "triage");
    let loose = session.ok("capture", json!({ "title": "Loose idea", "note": "seen somewhere" }));
    assert_eq!(loose["key"], "INBOX-1");
    let config = session.ok("get_configuration", json!({}));
    assert_eq!(
        config["active_dor_rules"],
        json!([
            "project",
            "description",
            "acceptance_criterion",
            "repository",
            "required_fields"
        ])
    );
    let projects = session.ok("list_projects", json!({}));
    assert_eq!(projects["projects"][0]["key"], "DEMO");
    assert_eq!(
        session.err("get_project", json!({ "key": "NOPE" }))["code"],
        "not_found"
    );
    assert_eq!(
        session.err("get_ticket", json!({ "key": "DEMO-99" }))["code"],
        "not_found"
    );
}

#[test]
fn reports_field_errors_and_readable_custom_fields() {
    let mut session = Session::new("demo-agent");
    demo(&mut session);
    let me = session.ws.human_ctx().expect("human");
    session
        .ws
        .create_custom_field(
            &me,
            serde_json::from_value(json!({ "key": "effort", "name": "Effort", "field_type": "select", "options": [{ "name": "S" }, { "name": "M" }] })).expect("field"),
        )
        .expect("field");
    let bad = session.err(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "" }, { "title": "Fine" }] }),
    );
    assert_eq!(bad["code"], "validation_failed");
    assert_eq!(bad["fields"][0]["field"], "tickets[0].title");
    let unknown = session.err(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "Sized", "custom_fields": { "effort": "XL" } }] }),
    );
    assert_eq!(unknown["code"], "validation_failed");
    session.ok(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "Sized", "custom_fields": { "effort": "m" } }] }),
    );
    let ticket = session.ok("get_ticket", json!({ "key": "DEMO-1" }));
    assert_eq!(ticket["custom_fields"]["effort"], "M", "option names, not ids");
    assert_eq!(
        session.err("get_ticket", json!({ "key": "DEMO-1", "extra": true }))["code"],
        "validation_failed"
    );
}

#[test]
fn a_client_cannot_act_as_the_human() {
    let mut session = Session::new("Sam Example");
    demo(&mut session);
    let created = session.ok("capture", json!({ "title": "Borrowed name" }));
    let ticket = session
        .ws
        .get_ticket(created["key"].as_str().expect("key"))
        .expect("ticket");
    assert_eq!(ticket.created_by.kind, waypoint_api::ActorKind::Agent);
    assert_eq!(ticket.created_by.handle, "sam-example-agent");
}

#[test]
fn serves_lines_and_survives_garbage() {
    let ws = Workspace::new(Arc::new(SqliteStore::in_memory().expect("store")));
    ws.initialize("en", "Sam Example").expect("init");
    let mut server = Server::new(ws, Some("demo-agent".into()));
    let input = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\nnot json\n\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n";
    let mut output = Vec::new();
    waypoint_mcp::serve(&mut server, &input[..], &mut output).expect("serve");
    let lines: Vec<Value> = String::from_utf8(output)
        .expect("utf8")
        .lines()
        .map(|l| serde_json::from_str(l).expect("json"))
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[1]["error"]["code"], -32700);
}

/// A line that is not UTF-8 is a parse error, as over HTTP: it is never read with a replacement
/// character and run.
#[test]
fn a_line_that_is_not_utf8_runs_nothing() {
    let ws = Workspace::new(Arc::new(SqliteStore::in_memory().expect("store")));
    ws.initialize("en", "Sam Example").expect("init");
    let mut server = Server::new(ws.clone(), Some("demo-agent".into()));
    let mut input =
        br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"capture","arguments":{"title":"Idea "#
            .to_vec();
    input.extend_from_slice(b"\xff\"}}}\n");
    let mut output = Vec::new();
    waypoint_mcp::serve(&mut server, &input[..], &mut output).expect("serve");
    let answer: Value = serde_json::from_slice(&output).expect("json");
    assert_eq!(answer["error"]["code"], -32700, "{answer}");
    assert_eq!(answer["id"], Value::Null);
    let inbox = ws
        .list_tickets(&waypoint_api::TicketFilter::default())
        .expect("tickets");
    assert_eq!(inbox.total, 0);
}

/// An id is a string, a number or null: any other is an invalid request, answered with a null id.
#[test]
fn a_request_with_an_object_id_is_invalid() {
    let mut session = Session::new("demo-agent");
    for id in [json!({ "a": 1 }), json!([1]), json!(true)] {
        let answer = session
            .server
            .handle(json!({ "jsonrpc": "2.0", "id": id, "method": "ping" }))
            .expect("answer");
        assert_eq!(answer["error"]["code"], -32600, "{answer}");
        assert_eq!(answer["id"], Value::Null, "{answer}");
        assert!(answer.get("result").is_none(), "{answer}");
    }
    for id in [json!("a"), json!(7), json!(1.5)] {
        let answer = session
            .server
            .handle(json!({ "jsonrpc": "2.0", "id": id, "method": "ping" }))
            .expect("answer");
        assert_eq!(answer["id"], id, "{answer}");
        assert_eq!(answer["result"], json!({}), "{answer}");
    }
}

#[test]
fn an_empty_or_nested_batch_is_an_invalid_request() {
    let mut session = Session::new("demo-agent");
    let empty = session.server.handle(json!([])).expect("an empty batch is answered");
    assert_eq!(empty["error"]["code"], -32600);
    assert_eq!(empty["id"], Value::Null);

    let ping = json!({ "jsonrpc": "2.0", "id": 7, "method": "ping" });
    let answers = session
        .server
        .handle(json!([[ping.clone()], 1, ping]))
        .expect("answers");
    let answers = answers.as_array().expect("an array");
    assert_eq!(answers.len(), 3);
    assert_eq!(answers[0]["error"]["code"], -32600, "a batch inside a batch is not run");
    assert_eq!(answers[1]["error"]["code"], -32600);
    assert_eq!(answers[2]["id"], 7);
}

#[test]
fn an_administrator_token_creates_no_label_through_the_mcp() {
    let mut session = Session::new("demo-agent");
    demo(&mut session);
    // The HTTP door of a server hands the MCP the context of the token's owner, an administrator here.
    let admin = session.ws.human_ctx().expect("human");
    assert!(admin.is_admin);
    session.server = Server::for_actor(session.ws.clone(), admin);
    let refused = session.err(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "Tagged", "labels": ["fresh"] }] }),
    );
    assert_eq!(refused["code"], "validation_failed");
    let labels = session.ws.configuration().expect("config").labels;
    assert!(labels.iter().all(|label| label.name != "fresh"));
}

/// The answers name repositories, links and milestones: no internal id a tool never takes as input.
#[test]
fn no_answer_leaks_an_internal_id() {
    let mut session = Session::new("demo-agent");
    demo(&mut session);
    session.ok(
        "create_milestone",
        json!({ "project": "DEMO", "name": "First cut", "goal": "Serve one table", "target_date": "2020-01-01" }),
    );
    session.ok(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "Order queue", "milestone": "First cut", "repository": "demo-game" }] }),
    );
    let linked = session.ok(
        "add_link",
        json!({ "key": "DEMO-1", "url": "https://git.example.com/demo/game/merge_requests/1", "kind": "merge_request" }),
    );
    assert_eq!(
        linked["repository"],
        json!({ "name": "demo-game", "remote_url": "https://git.example.com/demo/game.git", "local_path": "/tmp/demo-game", "default_branch": "main" })
    );
    assert_eq!(
        linked["links"],
        json!([{ "kind": "merge_request", "url": "https://git.example.com/demo/game/merge_requests/1", "title": "" }])
    );
    let project = session.ok("get_project", json!({ "key": "DEMO" }));
    assert!(project["project"]["repositories"][0].get("id").is_none(), "{project}");
    assert!(
        project["project"]["repositories"][0].get("project_id").is_none(),
        "{project}"
    );
    let overview = session.ok("get_overview", json!({}));
    let late = overview["watch"]
        .as_array()
        .expect("watch")
        .iter()
        .find(|item| item["kind"] == "late_milestone")
        .expect("late milestone")
        .clone();
    assert_eq!(late["milestone"], "First cut", "{late}");
    assert!(late.get("milestone_id").is_none(), "{late}");
}

/// A ticket in the trash is still read by key, but never passes for live work.
#[test]
fn a_ticket_in_the_trash_says_so() {
    let mut session = Session::new("demo-agent");
    demo(&mut session);
    session.ok(
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "Order queue" }] }),
    );
    assert_eq!(
        session.ok("get_ticket", json!({ "key": "DEMO-1" }))["is_in_trash"],
        false
    );
    let me = session.ws.human_ctx().expect("human");
    session.ws.delete_ticket(&me, "DEMO-1").expect("delete");
    let answer = session.rpc(
        "tools/call",
        json!({ "name": "get_ticket", "arguments": { "key": "DEMO-1" } }),
    );
    assert_eq!(answer["result"]["structuredContent"]["is_in_trash"], true, "{answer}");
    let text = answer["result"]["content"][0]["text"].as_str().expect("text");
    assert!(text.starts_with("DEMO-1 read (in the trash):"), "{text}");
}
