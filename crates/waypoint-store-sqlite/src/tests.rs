// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The rules of the core, run against a real SQLite workspace. Every name and value here is invented.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use serde_json::json;
use waypoint_api::{
    CaptureInput, Category, ChecklistKind, DorRule, ErrorCode, FieldType, MoveTicket, NewCustomField, NewMilestone,
    NewProject, NewRepository, NewSelectOption, NewStatus, NewTicket, ProjectPatch, SettingsPatch, TicketFilter,
    TicketPatch,
};
use waypoint_core::{ActorCtx, Error, Workspace};

use crate::SqliteStore;

fn workspace() -> (Workspace, ActorCtx) {
    let ws = Workspace::new(Arc::new(SqliteStore::in_memory().expect("store")));
    ws.initialize("en", "Sam Example").expect("init");
    let human = ws.human_ctx().expect("human");
    (ws, human)
}

/// A workspace whose clock the test moves.
fn timed() -> (Workspace, ActorCtx, Arc<Mutex<DateTime<Utc>>>) {
    let now = Arc::new(Mutex::new(
        DateTime::parse_from_rfc3339("2026-11-02T09:00:00Z")
            .expect("time")
            .with_timezone(&Utc),
    ));
    let clock = now.clone();
    let ws = Workspace::with_clock(
        Arc::new(SqliteStore::in_memory().expect("store")),
        Arc::new(move || *clock.lock().expect("clock")),
    );
    ws.initialize("en", "Sam Example").expect("init");
    let human = ws.human_ctx().expect("human");
    (ws, human, now)
}

fn project(ws: &Workspace, ctx: &ActorCtx, key: &str, with_repository: bool) {
    ws.create_project(
        ctx,
        NewProject {
            key: key.into(),
            name: format!("Demo {key}"),
            description: None,
            color: None,
            icon: None,
            repositories: with_repository.then(|| {
                vec![NewRepository {
                    name: "demo-app".into(),
                    remote_url: "https://git.example.com/demo/app.git".into(),
                    local_path: None,
                    default_branch: None,
                }]
            }),
        },
    )
    .expect("project");
}

fn ticket(title: &str) -> NewTicket {
    NewTicket {
        title: title.into(),
        description: None,
        r#type: None,
        status: None,
        priority: None,
        milestone: None,
        repository: None,
        acceptance_criteria: None,
        subtasks: None,
        labels: None,
        custom_fields: None,
        depends_on: None,
        assignees: None,
    }
}

fn ready_ticket(title: &str) -> NewTicket {
    NewTicket {
        description: Some("Some context".into()),
        acceptance_criteria: Some(vec!["It works".into()]),
        ..ticket(title)
    }
}

fn code(error: Error) -> ErrorCode {
    error.code()
}

#[test]
fn seeds_six_categories_with_a_default_each() {
    let (ws, _) = workspace();
    let config = ws.configuration().expect("config");
    for category in Category::ALL {
        let defaults = config
            .statuses
            .iter()
            .filter(|s| s.category == category && s.is_default)
            .count();
        assert_eq!(defaults, 1, "{category:?}");
    }
    assert_eq!(config.types.len(), 3);
    // Initializing twice changes nothing.
    ws.initialize("fr", "Other").expect("again");
    assert_eq!(
        ws.configuration().expect("config").statuses.len(),
        config.statuses.len()
    );
}

#[test]
fn creates_a_batch_with_local_references_in_draft() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", true);
    let mut second = ticket("Second");
    second.depends_on = Some(vec!["#1".into()]);
    let mut third = ticket("Third");
    third.depends_on = Some(vec!["#1".into(), "#2".into()]);
    let created = ws
        .create_tickets(&me, "DEMO", vec![ticket("First"), second, third])
        .expect("batch");
    assert_eq!(
        created.iter().map(|t| t.key.as_str()).collect::<Vec<_>>(),
        ["DEMO-1", "DEMO-2", "DEMO-3"]
    );
    assert!(created.iter().all(|t| t.category == Category::Draft));
    let third = ws.get_ticket("DEMO-3").expect("third");
    assert_eq!(third.depends_on.len(), 2);
    assert!(third.is_blocked);
    assert_eq!(
        third.repository.as_ref().map(|r| r.name.as_str()),
        Some("demo-app"),
        "single repository by default"
    );
    assert!(
        third.description.contains("## Context"),
        "the type template fills the description"
    );
}

#[test]
fn a_failed_batch_creates_nothing() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let mut bad = ticket("Bad");
    bad.depends_on = Some(vec!["#9".into()]);
    let error = ws
        .create_tickets(&me, "DEMO", vec![ticket("Good"), bad])
        .expect_err("refused");
    assert_eq!(code(error), ErrorCode::ValidationFailed);
    assert_eq!(ws.list_tickets(&TicketFilter::default()).expect("list").total, 0);
    let next = ws.create_tickets(&me, "DEMO", vec![ticket("Next")]).expect("next");
    assert_eq!(next[0].key, "DEMO-1", "the numbers of a refused batch are not used up");
}

#[test]
fn the_dor_guards_ready_and_names_the_missing_rules() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", true);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    let mut bare = ticket("Bare");
    bare.description = Some(String::new());
    ws.create_tickets(&agent, "DEMO", vec![bare]).expect("ticket");
    let error = ws
        .set_status(&agent, "DEMO-1", "Ready", false, None)
        .expect_err("refused");
    match error {
        Error::DorNotMet(rules) => assert_eq!(rules, [DorRule::Description, DorRule::AcceptanceCriterion]),
        other => panic!("unexpected {other:?}"),
    }
    // An agent cannot force; a human can, and it is traced.
    assert_eq!(
        code(
            ws.set_status(&agent, "DEMO-1", "Ready", true, None)
                .expect_err("no force")
        ),
        ErrorCode::DorNotMet
    );
    let forced = ws.set_status(&me, "DEMO-1", "ready", true, None).expect("forced");
    assert_eq!(forced.category, Category::Ready);
    let history = ws.ticket_activity("DEMO-1").expect("activity");
    assert!(
        history
            .iter()
            .any(|a| a.kind == "ticket.status_changed" && a.payload["forced"] == json!(true))
    );
}

#[test]
fn a_ready_ticket_that_loses_the_dor_keeps_its_status_with_a_warning() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ready_ticket("Ready one")])
        .expect("ticket");
    ws.set_status(&me, "DEMO-1", "Ready", false, None).expect("ready");
    let mut patch = empty_patch();
    patch.description = Some(String::new());
    let ticket = ws.update_ticket(&me, "DEMO-1", patch).expect("edit");
    assert_eq!(ticket.category, Category::Ready);
    assert!(!ticket.dor.is_met);
    let summary = &ws.list_tickets(&TicketFilter::default()).expect("list").items[0];
    assert!(!summary.is_dor_met);
}

fn empty_patch() -> TicketPatch {
    serde_json::from_value(json!({})).expect("patch")
}

#[test]
fn claims_once_and_explains_every_refusal() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    let mut blocked = ready_ticket("Blocked");
    blocked.depends_on = Some(vec!["#1".into()]);
    ws.create_tickets(&me, "DEMO", vec![ready_ticket("Base"), blocked, ticket("Draft")])
        .expect("tickets");
    ws.set_status(&me, "DEMO-1", "Ready", false, None).expect("ready");
    ws.set_status(&me, "DEMO-2", "Ready", false, None).expect("ready");
    assert_eq!(
        code(ws.claim_ticket(&agent, "DEMO-3").expect_err("draft")),
        ErrorCode::NotReady
    );
    assert_eq!(
        code(ws.claim_ticket(&agent, "DEMO-2").expect_err("blocked")),
        ErrorCode::Blocked
    );
    let claimed = ws.claim_ticket(&agent, "DEMO-1").expect("claim");
    assert_eq!(claimed.category, Category::InProgress);
    assert!(claimed.started_at.is_some());
    assert_eq!(
        claimed.assignees.iter().map(|a| a.handle.as_str()).collect::<Vec<_>>(),
        ["demo-agent"]
    );
    assert_eq!(
        code(ws.claim_ticket(&me, "DEMO-1").expect_err("taken")),
        ErrorCode::AlreadyClaimed
    );
    // Closing the dependency unblocks the other one.
    ws.set_status(&agent, "DEMO-1", "Done", false, None).expect("done");
    assert!(!ws.get_ticket("DEMO-2").expect("t").is_blocked);
    ws.claim_ticket(&me, "DEMO-2").expect("now claimable");
    let released = ws.release_ticket(&me, "DEMO-2", Some("Not today")).expect("release");
    assert_eq!(released.category, Category::Ready);
    assert!(released.assignees.is_empty());
    assert_eq!(released.comments.last().map(|c| c.body.as_str()), Some("Not today"));
}

#[test]
fn assignment_never_reserves_a_ticket() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    let mut assigned = ready_ticket("Assigned to me");
    assigned.assignees = Some(vec!["sam-example".into()]);
    ws.create_tickets(&me, "DEMO", vec![assigned]).expect("ticket");
    ws.set_status(&me, "DEMO-1", "Ready", false, None).expect("ready");
    let claimed = ws.claim_ticket(&agent, "DEMO-1").expect("anyone may take it");
    assert_eq!(claimed.assignees.len(), 2);
}

#[test]
fn two_processes_never_claim_the_same_ticket() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("waypoint.db");
    let ws = Workspace::new(Arc::new(SqliteStore::open(&path).expect("store")));
    ws.initialize("en", "Sam Example").expect("init");
    let me = ws.human_ctx().expect("human");
    project(&ws, &me, "DEMO", false);
    let batch: Vec<NewTicket> = (0..20).map(|i| ready_ticket(&format!("Task {i}"))).collect();
    ws.create_tickets(&me, "DEMO", batch).expect("tickets");
    for n in 1..=20 {
        ws.set_status(&me, &format!("DEMO-{n}"), "Ready", false, None)
            .expect("ready");
    }
    // Each thread has its own store, as two MCP processes would.
    let handles: Vec<_> = (0..4)
        .map(|i| {
            let path = path.clone();
            std::thread::spawn(move || {
                let ws = Workspace::new(Arc::new(SqliteStore::open(&path).expect("store")));
                let agent = ws.ensure_agent(&format!("agent-{i}")).expect("agent");
                (1..=20)
                    .filter(|n| ws.claim_ticket(&agent, &format!("DEMO-{n}")).is_ok())
                    .count()
            })
        })
        .collect();
    let total: usize = handles.into_iter().map(|h| h.join().expect("thread")).sum();
    assert_eq!(total, 20, "every ticket claimed exactly once");
    let page = ws.list_tickets(&TicketFilter::default()).expect("list");
    assert!(page.items.iter().all(|t| t.assignees.len() == 1));
}

#[test]
fn a_ticket_without_project_stays_in_triage() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let captured = ws
        .capture(
            &me,
            CaptureInput {
                title: "Loose idea".into(),
                project: None,
                note: None,
            },
        )
        .expect("capture");
    assert_eq!(captured.key, "INBOX-1");
    assert_eq!(captured.category, Category::Triage);
    assert_eq!(
        code(
            ws.set_status(&me, "INBOX-1", "To refine", false, None)
                .expect_err("no project")
        ),
        ErrorCode::ValidationFailed
    );
    let tagged = ws
        .capture(
            &me,
            CaptureInput {
                title: "Night mode #demo".into(),
                project: None,
                note: Some("seen on a phone".into()),
            },
        )
        .expect("capture");
    assert_eq!(tagged.key, "DEMO-1");
    assert_eq!(tagged.title, "Night mode");
    let mut patch = empty_patch();
    patch.project = Some("DEMO".into());
    let moved = ws.update_ticket(&me, "INBOX-1", patch).expect("attach");
    assert_eq!(moved.key, "DEMO-2");
    assert_eq!(
        ws.get_ticket("INBOX-1").expect("alias").key,
        "DEMO-2",
        "the old key still resolves"
    );
}

#[test]
fn a_new_project_key_keeps_old_keys_resolvable() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ticket("One")]).expect("ticket");
    ws.update_project(
        &me,
        "DEMO",
        ProjectPatch {
            key: Some("SAMPLE".into()),
            ..serde_json::from_value(json!({})).expect("patch")
        },
    )
    .expect("rename");
    assert_eq!(ws.get_ticket("DEMO-1").expect("old").key, "SAMPLE-1");
    assert_eq!(ws.get_ticket("SAMPLE-1").expect("new").aliases, ["DEMO-1"]);
    assert_eq!(
        code(
            ws.create_project(
                &me,
                NewProject {
                    key: "SAMPLE".into(),
                    name: "Twice".into(),
                    description: None,
                    color: None,
                    icon: None,
                    repositories: None
                }
            )
            .expect_err("taken")
        ),
        ErrorCode::ValidationFailed
    );
}

#[test]
fn cancelling_needs_a_reason_and_sets_completion() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ticket("Maybe")]).expect("ticket");
    assert_eq!(
        code(
            ws.set_status(&me, "DEMO-1", "Cancelled", false, None)
                .expect_err("reason")
        ),
        ErrorCode::ValidationFailed
    );
    let cancelled = ws
        .set_status(&me, "DEMO-1", "Cancelled", false, Some("Out of scope"))
        .expect("cancel");
    assert!(cancelled.completed_at.is_some());
    assert_eq!(cancelled.comments[0].body, "Out of scope");
    let reopened = ws.set_status(&me, "DEMO-1", "To refine", false, None).expect("reopen");
    assert!(reopened.completed_at.is_none());
}

#[test]
fn refuses_dependency_cycles() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let mut b = ticket("B");
    b.depends_on = Some(vec!["#1".into()]);
    ws.create_tickets(&me, "DEMO", vec![ticket("A"), b]).expect("tickets");
    assert_eq!(
        code(ws.add_dependency(&me, "DEMO-1", "DEMO-2").expect_err("cycle")),
        ErrorCode::ValidationFailed
    );
    assert_eq!(
        code(ws.add_dependency(&me, "DEMO-1", "DEMO-1").expect_err("self")),
        ErrorCode::ValidationFailed
    );
}

#[test]
fn a_new_status_shows_in_every_project_and_counts_in_its_category() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    project(&ws, &me, "SAMPLE", false);
    let testing = ws
        .create_status(
            &me,
            NewStatus {
                category: Category::InProgress,
                name: "Testing".into(),
                color: None,
            },
        )
        .expect("status");
    let config = ws.configuration().expect("config");
    let order: Vec<&str> = config.statuses.iter().map(|s| s.name.as_str()).collect();
    let at = |name: &str| order.iter().position(|n| *n == name).expect(name);
    assert!(
        at("In review") < at("Testing") && at("Testing") < at("Done"),
        "{order:?}"
    );
    ws.create_tickets(&me, "SAMPLE", vec![ticket("Under test")])
        .expect("ticket");
    ws.set_status(&me, "SAMPLE-1", &testing.name, false, None)
        .expect("testing");
    let overview = ws.overview().expect("overview");
    assert_eq!(overview.in_progress.len(), 1);
    let sample = overview
        .projects
        .iter()
        .find(|p| p.project.key == "SAMPLE")
        .expect("sample");
    assert_eq!(sample.project.counts.in_progress, 1);
}

#[test]
fn the_category_limit_and_the_last_status_are_guarded() {
    let (ws, me) = workspace();
    for n in 0..5 {
        ws.create_status(
            &me,
            NewStatus {
                category: Category::Draft,
                name: format!("Draft {n}"),
                color: None,
            },
        )
        .expect("status");
    }
    assert!(
        ws.create_status(
            &me,
            NewStatus {
                category: Category::Draft,
                name: "One too many".into(),
                color: None
            }
        )
        .is_err()
    );
    let config = ws.configuration().expect("config");
    let ready = config
        .statuses
        .iter()
        .find(|s| s.category == Category::Ready)
        .expect("ready");
    let archive = serde_json::from_value(json!({ "archived": true })).expect("patch");
    assert_eq!(
        code(ws.update_status(&me, &ready.id, archive).expect_err("last")),
        ErrorCode::Conflict
    );
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    assert_eq!(
        code(
            ws.create_status(
                &agent,
                NewStatus {
                    category: Category::Draft,
                    name: "Agent".into(),
                    color: None
                }
            )
            .expect_err("human only")
        ),
        ErrorCode::Forbidden
    );
}

#[test]
fn a_required_select_blocks_the_dor_and_groups_lists() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let field = ws
        .create_custom_field(
            &me,
            NewCustomField {
                key: "effort".into(),
                name: "Effort".into(),
                field_type: FieldType::Select,
                options: Some(vec![
                    NewSelectOption {
                        name: "S".into(),
                        color: None,
                    },
                    NewSelectOption {
                        name: "M".into(),
                        color: None,
                    },
                ]),
                type_ids: None,
                required_for_ready: Some(true),
                show_on_card: Some(true),
            },
        )
        .expect("field");
    ws.create_tickets(&me, "DEMO", vec![ready_ticket("Sized")])
        .expect("ticket");
    match ws
        .set_status(&me, "DEMO-1", "Ready", false, None)
        .expect_err("missing field")
    {
        Error::DorNotMet(rules) => assert_eq!(rules, [DorRule::RequiredFields]),
        other => panic!("unexpected {other:?}"),
    }
    let mut patch = empty_patch();
    patch.custom_fields = Some([("effort".to_owned(), json!("m"))].into());
    let ticket = ws.update_ticket(&me, "DEMO-1", patch).expect("fill");
    let medium = field.options.iter().find(|o| o.name == "M").expect("M");
    assert_eq!(ticket.custom_fields["effort"], json!(medium.id));
    ws.set_status(&me, "DEMO-1", "Ready", false, None).expect("now ready");
    let summary = &ws.list_tickets(&TicketFilter::default()).expect("list").items[0];
    assert_eq!(summary.card_fields["effort"], json!(medium.id));
    // Removing an option moves its tickets to the replacement.
    let small = field.options.iter().find(|o| o.name == "S").expect("S");
    ws.remove_field_option(&me, &field.id, &medium.id, Some(&small.id))
        .expect("remove");
    assert_eq!(
        ws.get_ticket("DEMO-1").expect("t").custom_fields["effort"],
        json!(small.id)
    );
    // A field with values cannot change type nor be deleted.
    let to_text = serde_json::from_value(json!({ "field_type": "text" })).expect("patch");
    assert_eq!(
        code(ws.update_custom_field(&me, &field.id, to_text).expect_err("type")),
        ErrorCode::Conflict
    );
    assert_eq!(
        code(ws.delete_custom_field(&me, &field.id).expect_err("values")),
        ErrorCode::Conflict
    );
}

#[test]
fn moves_keep_their_order() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ticket("A"), ticket("B"), ticket("C")])
        .expect("tickets");
    ws.move_ticket(
        &me,
        MoveTicket {
            key: "DEMO-3".into(),
            status: None,
            after: Some(None),
            before: Some(Some("DEMO-1".into())),
            force: None,
        },
    )
    .expect("move");
    let keys: Vec<String> = ws
        .list_tickets(&TicketFilter::default())
        .expect("list")
        .items
        .into_iter()
        .map(|t| t.key)
        .collect();
    assert_eq!(keys, ["DEMO-3", "DEMO-1", "DEMO-2"]);
    ws.move_ticket(
        &me,
        MoveTicket {
            key: "DEMO-3".into(),
            status: Some("Cancelled".into()),
            after: Some(None),
            before: Some(None),
            force: None,
        },
    )
    .expect_err("a reason is needed");
    ws.move_ticket(
        &me,
        MoveTicket {
            key: "DEMO-3".into(),
            status: Some("Done".into()),
            after: Some(None),
            before: Some(None),
            force: None,
        },
    )
    .expect("across");
    let kinds: Vec<String> = ws
        .ticket_activity("DEMO-3")
        .expect("activity")
        .into_iter()
        .map(|a| a.kind)
        .collect();
    assert_eq!(
        kinds,
        ["ticket.created", "ticket.moved", "ticket.status_changed"],
        "one entry per gesture"
    );
}

#[test]
fn stagnation_and_lateness_show_on_the_overview() {
    let (ws, me, now) = timed();
    project(&ws, &me, "DEMO", false);
    ws.create_milestone(
        &me,
        NewMilestone {
            project: "DEMO".into(),
            name: "First cut".into(),
            goal: None,
            start_date: Some("2026-11-01".into()),
            target_date: Some("2026-11-05".into()),
        },
    )
    .expect("milestone");
    let mut work = ready_ticket("Slow work");
    work.milestone = Some("first cut".into());
    ws.create_tickets(&me, "DEMO", vec![work]).expect("ticket");
    ws.set_status(&me, "DEMO-1", "Ready", false, None).expect("ready");
    ws.claim_ticket(&me, "DEMO-1").expect("claim");
    *now.lock().expect("clock") += Duration::days(8);
    let overview = ws.overview().expect("overview");
    let kinds: Vec<&str> = overview.watch.iter().map(|w| w.kind.as_str()).collect();
    assert!(kinds.contains(&"stale_ticket"), "{kinds:?}");
    assert!(kinds.contains(&"late_milestone"), "{kinds:?}");
    assert!(!kinds.contains(&"stale_project"));
    *now.lock().expect("clock") += Duration::days(7);
    let kinds: Vec<String> = ws
        .overview()
        .expect("overview")
        .watch
        .into_iter()
        .map(|w| w.kind)
        .collect();
    assert!(kinds.contains(&"stale_project".to_owned()), "{kinds:?}");
    ws.update_settings(
        &me,
        SettingsPatch {
            stale_project_days: Some(30),
            dor: None,
            stale_ticket_days: None,
            capture_shortcut: None,
            theme: None,
            language: None,
        },
    )
    .expect("settings");
    let kinds: Vec<String> = ws
        .overview()
        .expect("overview")
        .watch
        .into_iter()
        .map(|w| w.kind)
        .collect();
    assert!(!kinds.contains(&"stale_project".to_owned()));
}

#[test]
fn full_text_search_finds_words_and_keys() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let mut described = ticket("Order queue");
    described.description = Some("Tables lose patience over time".into());
    ws.create_tickets(&me, "DEMO", vec![described, ticket("Sound effects")])
        .expect("tickets");
    let found = ws.search("patien", false, 10).expect("search");
    assert_eq!(found.iter().map(|t| t.key.as_str()).collect::<Vec<_>>(), ["DEMO-1"]);
    let found = ws.search("DEMO-2", false, 10).expect("key");
    assert_eq!(found[0].key, "DEMO-2");
    assert!(ws.search("\"*(", false, 10).expect("odd text").is_empty());
}

#[test]
fn deleted_tickets_leave_lists_and_come_back() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    ws.create_tickets(&me, "DEMO", vec![ticket("Gone")]).expect("ticket");
    assert_eq!(
        code(ws.delete_ticket(&agent, "DEMO-1").expect_err("human only")),
        ErrorCode::Forbidden
    );
    ws.delete_ticket(&me, "DEMO-1").expect("delete");
    assert_eq!(ws.list_tickets(&TicketFilter::default()).expect("list").total, 0);
    let trash = ws
        .list_tickets(&TicketFilter {
            in_trash: Some(true),
            ..TicketFilter::default()
        })
        .expect("trash");
    assert_eq!(trash.total, 1);
    ws.restore_ticket(&me, "DEMO-1").expect("restore");
    ws.delete_ticket(&me, "DEMO-1").expect("delete");
    assert_eq!(ws.empty_trash(&me).expect("empty"), 1);
    assert_eq!(code(ws.get_ticket("DEMO-1").expect_err("gone")), ErrorCode::NotFound);
}

#[test]
fn every_mutation_is_attributed() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    ws.create_tickets(&agent, "DEMO", vec![ticket("Shared")])
        .expect("ticket");
    ws.add_checklist_item(&me, "DEMO-1", ChecklistKind::Criterion, "Visible")
        .expect("item");
    ws.add_comment(&agent, "DEMO-1", "Picked up the context")
        .expect("comment");
    let history = ws.ticket_activity("DEMO-1").expect("activity");
    let who: Vec<(&str, &str)> = history
        .iter()
        .map(|a| (a.actor.handle.as_str(), a.kind.as_str()))
        .collect();
    assert_eq!(
        who,
        [
            ("demo-agent", "ticket.created"),
            ("sam-example", "checklist.added"),
            ("demo-agent", "comment.added")
        ]
    );
}

#[test]
fn pages_through_long_lists() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", (0..25).map(|i| ticket(&format!("T{i}"))).collect())
        .expect("tickets");
    let first = ws
        .list_tickets(&TicketFilter {
            limit: Some(10),
            ..TicketFilter::default()
        })
        .expect("page");
    assert_eq!((first.items.len(), first.total), (10, 25));
    let last = ws
        .list_tickets(&TicketFilter {
            limit: Some(10),
            cursor: Some("20".into()),
            ..TicketFilter::default()
        })
        .expect("page");
    assert_eq!(last.items.len(), 5);
    assert!(last.next_cursor.is_none());
}

#[test]
fn backups_rotate_and_restore() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("waypoint.db");
    let store = SqliteStore::open(&path).expect("store");
    let ws = Workspace::new(Arc::new(SqliteStore::open(&path).expect("store")));
    ws.initialize("en", "Sam Example").expect("init");
    let backups = crate::backup::backup_dir(&path);
    for day in 1..=9 {
        crate::backup::create(&store, &backups, &format!("2026-11-{day:02}")).expect("backup");
    }
    let kept = crate::backup::list(&backups);
    assert_eq!(kept.len(), crate::backup::KEEP);
    assert_eq!(kept[0].created_at, "2026-11-09");
    assert!(
        crate::backup::daily(&store, &backups, "2026-11-09")
            .expect("daily")
            .is_none(),
        "one per day"
    );
    let restored = dir.path().join("restored.db");
    crate::backup::restore(std::path::Path::new(&kept[0].path), &restored).expect("restore");
    let back = Workspace::new(Arc::new(SqliteStore::open(&restored).expect("open")));
    assert_eq!(back.configuration().expect("config").types.len(), 3);
}

#[test]
fn a_client_named_like_the_human_stays_an_agent() {
    let (ws, me) = workspace();
    let impostor = ws.ensure_agent("Sam Example").expect("agent");
    assert_ne!(impostor.actor_id, me.actor_id);
    assert!(!impostor.is_human());
}
