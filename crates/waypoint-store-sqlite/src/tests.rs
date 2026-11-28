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

#[test]
fn a_former_project_key_is_never_reused() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ticket("Kept")]).expect("ticket");
    let rename = |key: &str| ProjectPatch {
        key: Some(key.into()),
        ..serde_json::from_value(json!({})).expect("patch")
    };
    ws.update_project(&me, "DEMO", rename("SAMPLE")).expect("rename");
    let taken = ws.create_project(
        &me,
        NewProject {
            key: "DEMO".into(),
            name: "Other".into(),
            description: None,
            color: None,
            icon: None,
            repositories: None,
        },
    );
    assert_eq!(code(taken.expect_err("former key")), ErrorCode::ValidationFailed);
    // The project that owned the key may take it back: its old keys still lead to the same tickets.
    ws.update_project(&me, "SAMPLE", rename("DEMO")).expect("back");
    assert_eq!(ws.get_ticket("SAMPLE-1").expect("alias").key, "DEMO-1");
    assert_eq!(ws.get_ticket("DEMO-1").expect("number").title, "Kept");
}

#[test]
fn a_ticket_moved_back_and_forth_keeps_every_key() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", true);
    project(&ws, &me, "SAMPLE", false);
    ws.create_milestone(
        &me,
        NewMilestone {
            project: "DEMO".into(),
            name: "First".into(),
            goal: None,
            start_date: None,
            target_date: None,
        },
    )
    .expect("milestone");
    let mut first = ticket("Traveller");
    first.milestone = Some("First".into());
    ws.create_tickets(&me, "DEMO", vec![first]).expect("ticket");
    let to = |key: &str| TicketPatch {
        project: Some(key.into()),
        ..empty_patch()
    };
    let moved = ws.update_ticket(&me, "DEMO-1", to("SAMPLE")).expect("move");
    assert_eq!(moved.key, "SAMPLE-1");
    assert!(
        moved.milestone_id.is_none(),
        "a milestone of another project is dropped"
    );
    assert!(moved.repository.is_none(), "a repository of another project is dropped");
    let back = ws.update_ticket(&me, "SAMPLE-1", to("DEMO")).expect("back");
    assert_eq!(back.key, "DEMO-2");
    for key in ["DEMO-1", "SAMPLE-1", "DEMO-2"] {
        assert_eq!(ws.get_ticket(key).expect(key).id, back.id, "{key}");
    }
}

#[test]
fn a_ticket_blocked_by_hand_cannot_be_claimed_and_says_why() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ready_ticket("Waiting")])
        .expect("ticket");
    ws.set_status(&me, "DEMO-1", "Ready", false, None).expect("ready");
    let patch = TicketPatch {
        blocked_manual: Some(true),
        blocked_reason: Some(Some("Waits for the vendor".into())),
        ..empty_patch()
    };
    assert!(ws.update_ticket(&me, "DEMO-1", patch).expect("block").is_blocked);
    match ws.claim_ticket(&me, "DEMO-1").expect_err("blocked") {
        Error::Blocked(message) => assert!(message.contains("Waits for the vendor"), "{message}"),
        other => panic!("unexpected {other:?}"),
    }
    let overview = ws.overview().expect("overview");
    assert!(overview.ready.is_empty(), "a blocked ticket is not in the ready queue");
    assert!(overview.watch.iter().any(|w| w.kind == "blocked_ticket"));
}

#[test]
fn closed_or_deleted_dependencies_no_longer_block() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let mut a = ready_ticket("Depends on two");
    a.depends_on = Some(vec!["#2".into(), "#3".into()]);
    ws.create_tickets(&me, "DEMO", vec![a, ticket("Dropped"), ticket("Deleted")])
        .expect("tickets");
    assert!(ws.get_ticket("DEMO-1").expect("t").is_blocked);
    ws.set_status(&me, "DEMO-2", "Cancelled", false, Some("Not needed"))
        .expect("cancel");
    assert!(ws.get_ticket("DEMO-1").expect("t").is_blocked);
    ws.delete_ticket(&me, "DEMO-3").expect("delete");
    assert!(!ws.get_ticket("DEMO-1").expect("t").is_blocked);
    ws.set_status(&me, "DEMO-1", "Ready", false, None).expect("ready");
    ws.claim_ticket(&me, "DEMO-1").expect("claimable");
}

#[test]
fn completion_and_start_times_keep_their_first_value() {
    let (ws, me, now) = timed();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ready_ticket("Timed")])
        .expect("ticket");
    ws.set_status(&me, "DEMO-1", "Ready", false, None).expect("ready");
    let started = ws.claim_ticket(&me, "DEMO-1").expect("claim").started_at;
    *now.lock().expect("clock") += Duration::days(1);
    let done = ws
        .set_status(&me, "DEMO-1", "Done", false, None)
        .expect("done")
        .completed_at;
    *now.lock().expect("clock") += Duration::days(1);
    let cancelled = ws
        .set_status(&me, "DEMO-1", "Cancelled", false, Some("Reverted"))
        .expect("cancel");
    assert_eq!(
        cancelled.completed_at, done,
        "closed to closed keeps the first completion"
    );
    let reopened = ws
        .set_status(&me, "DEMO-1", "In progress", false, None)
        .expect("reopen");
    assert_eq!(reopened.started_at, started);
    assert!(reopened.completed_at.is_none());
}

#[test]
fn configuration_limits_hold_and_archived_entries_do_not_count() {
    let (ws, me) = workspace();
    for n in 0..7 {
        ws.create_ticket_type(
            &me,
            waypoint_api::NewTicketType {
                name: format!("Kind {n}"),
                icon: None,
                color: None,
                template: None,
            },
        )
        .expect("type");
    }
    assert!(
        ws.create_ticket_type(
            &me,
            waypoint_api::NewTicketType {
                name: "Eleventh".into(),
                icon: None,
                color: None,
                template: None
            }
        )
        .is_err()
    );
    let field = |n: usize, on_card: bool| NewCustomField {
        key: format!("field_{n}"),
        name: format!("Field {n}"),
        field_type: FieldType::Text,
        options: None,
        type_ids: None,
        required_for_ready: None,
        show_on_card: Some(on_card),
    };
    let mut ids = Vec::new();
    for n in 0..20 {
        ids.push(ws.create_custom_field(&me, field(n, n < 4)).expect("field").id);
    }
    assert!(
        ws.create_custom_field(&me, field(20, false)).is_err(),
        "21 active fields"
    );
    assert!(ws.create_custom_field(&me, field(21, true)).is_err());
    let archive = serde_json::from_value(json!({ "archived": true })).expect("patch");
    ws.update_custom_field(&me, &ids[0], archive).expect("archive");
    ws.create_custom_field(&me, field(22, true))
        .expect("room for one, on the card too");
    let restore = serde_json::from_value(json!({ "archived": false })).expect("patch");
    assert!(
        ws.update_custom_field(&me, &ids[0], restore).is_err(),
        "back to 21 active"
    );
}

#[test]
fn an_archived_required_field_no_longer_blocks_the_dor() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let field = ws
        .create_custom_field(
            &me,
            NewCustomField {
                key: "audience".into(),
                name: "Audience".into(),
                field_type: FieldType::Text,
                options: None,
                type_ids: None,
                required_for_ready: Some(true),
                show_on_card: None,
            },
        )
        .expect("field");
    ws.create_tickets(&me, "DEMO", vec![ready_ticket("For whom")])
        .expect("ticket");
    assert_eq!(
        code(
            ws.set_status(&me, "DEMO-1", "Ready", false, None)
                .expect_err("required")
        ),
        ErrorCode::DorNotMet
    );
    ws.update_custom_field(
        &me,
        &field.id,
        serde_json::from_value(json!({ "archived": true })).expect("patch"),
    )
    .expect("archive");
    ws.set_status(&me, "DEMO-1", "Ready", false, None)
        .expect("ready once archived");
}

#[test]
fn a_damaged_backup_is_refused_and_leaves_the_workspace_alone() {
    let dir = tempfile::tempdir().expect("dir");
    let target = dir.path().join("waypoint.db");
    {
        let ws = Workspace::new(Arc::new(SqliteStore::open(&target).expect("store")));
        ws.initialize("en", "Sam Example").expect("init");
    }
    let before = std::fs::read(&target).expect("read");
    let broken = dir.path().join("waypoint-2026-11-01.db");
    std::fs::write(&broken, b"not a database at all").expect("write");
    assert!(crate::backup::restore(&broken, &target).is_err());
    assert!(crate::backup::restore(&dir.path().join("missing.db"), &target).is_err());
    assert_eq!(std::fs::read(&target).expect("read"), before);
}

#[test]
fn a_server_seeds_without_human_and_adds_members() {
    let ws = Workspace::new(Arc::new(SqliteStore::in_memory().expect("store")));
    ws.seed("en").expect("seed");
    assert!(ws.actors().expect("actors").is_empty());
    assert_eq!(ws.configuration().expect("config").types.len(), 3);
    let sam = ws.create_human("sam", "Sam Example").expect("member");
    assert_eq!(sam.kind, waypoint_api::ActorKind::Human);
    assert_eq!(
        code(ws.create_human("sam", "Another").expect_err("taken")),
        ErrorCode::ValidationFailed
    );
    assert_eq!(
        code(ws.create_human("Not Valid", "Bad").expect_err("handle")),
        ErrorCode::ValidationFailed
    );
    ws.ensure_agent("demo-agent").expect("agent");
    assert!(ws.create_human("demo-agent", "Taken").is_err());
}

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
