// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The workflow: the Definition of Ready, the claim, blocking, cancelling and the timestamps it keeps.

use std::sync::Arc;

use chrono::Duration;
use serde_json::json;
use waypoint_api::{Category, DorRule, ErrorCode, LinkKind, NewTicket, TicketFilter, TicketPatch};
use waypoint_core::{Error, Workspace};

use super::{code, empty_patch, project, ready_ticket, ticket, timed, workspace};
use crate::SqliteStore;

#[test]
fn a_ready_ticket_of_an_archived_project_cannot_be_claimed() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    ws.create_tickets(&me, "DEMO", vec![ready_ticket("Ready")])
        .expect("ticket");
    ws.set_status(&me, "DEMO-1", "Ready", false, None).expect("ready");
    ws.archive_project(&me, "DEMO", true).expect("archive");
    assert_eq!(
        code(ws.claim_ticket(&agent, "DEMO-1").expect_err("archived")),
        ErrorCode::Conflict
    );
    ws.archive_project(&me, "DEMO", false).expect("restore");
    assert_eq!(
        ws.claim_ticket(&agent, "DEMO-1").expect("claim").category,
        Category::InProgress
    );
}

#[test]
fn a_batch_starts_a_ticket_on_a_closed_one_whatever_their_order() {
    for flipped in [false, true] {
        let (ws, me) = workspace();
        project(&ws, &me, "DEMO", true);
        let started = NewTicket {
            status: Some("in_progress".into()),
            depends_on: Some(vec![if flipped { "#1" } else { "#2" }.into()]),
            ..ready_ticket("Started")
        };
        let finished = NewTicket {
            status: Some("done".into()),
            ..ready_ticket("Finished")
        };
        let batch = if flipped {
            vec![finished, started]
        } else {
            vec![started, finished]
        };
        let created = ws.create_tickets(&me, "DEMO", batch).expect("batch");
        let mut categories: Vec<Category> = created.iter().map(|t| t.category).collect();
        categories.sort_by_key(|c| c.as_str());
        assert_eq!(categories, [Category::Done, Category::InProgress], "flipped {flipped}");
    }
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
fn a_template_left_untouched_follows_a_type_change_and_still_fails_the_dor() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let mut bug = ticket("Crash on start");
    bug.r#type = Some("Bug".into());
    bug.acceptance_criteria = Some(vec!["It starts".into()]);
    let created = ws.create_tickets(&me, "DEMO", vec![bug]).expect("ticket");
    assert!(created[0].description.starts_with("## Context"));
    let to_task = TicketPatch {
        r#type: Some("Task".into()),
        ..empty_patch()
    };
    let task = ws.update_ticket(&me, "DEMO-1", to_task).expect("type");
    assert_eq!(task.description, "## Context\n\n\n## Technical notes\n");
    match ws
        .set_status(&me, "DEMO-1", "Ready", false, None)
        .expect_err("template")
    {
        Error::DorNotMet(rules) => assert_eq!(rules, [DorRule::Description]),
        other => panic!("unexpected {other:?}"),
    }
    // A written description stays as it is.
    let mut written = empty_patch();
    written.description = Some("The application crashes when the cache is empty.".into());
    ws.update_ticket(&me, "DEMO-1", written).expect("write");
    let to_bug = TicketPatch {
        r#type: Some("Bug".into()),
        ..empty_patch()
    };
    let bug = ws.update_ticket(&me, "DEMO-1", to_bug).expect("type");
    assert_eq!(bug.description, "The application crashes when the cache is empty.");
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
fn a_claimed_ticket_joins_the_end_of_its_new_column() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    ws.create_tickets(&me, "DEMO", vec![ready_ticket("Claimed"), ready_ticket("Started")])
        .expect("tickets");
    ws.set_status(&me, "DEMO-1", "Ready", false, None).expect("ready");
    ws.set_status(&me, "DEMO-2", "Ready", false, None).expect("ready");
    let started = ws
        .set_status(&me, "DEMO-2", "In progress", false, None)
        .expect("started");
    let claimed = ws.claim_ticket(&agent, "DEMO-1").expect("claim");
    assert_eq!(claimed.status_id, started.status_id);
    assert!(
        claimed.position > started.position,
        "{} after {}",
        claimed.position,
        started.position
    );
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

/// A status change, a move on the board or a batch created in progress never skips the checks of a claim.
#[test]
fn a_status_change_holds_what_a_claim_enforces() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    let mut waits = ready_ticket("Waits");
    waits.depends_on = Some(vec!["#1".into()]);
    ws.create_tickets(&me, "DEMO", vec![ticket("Unrefined"), waits, ready_ticket("Refined")])
        .expect("tickets");

    // Into the work from draft: the DoR, forced only by a person, and traced.
    match ws
        .set_status(&agent, "DEMO-1", "In progress", false, None)
        .expect_err("dor")
    {
        Error::DorNotMet(rules) => assert_eq!(rules, [DorRule::Description, DorRule::AcceptanceCriterion]),
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(
        code(
            ws.set_status(&agent, "DEMO-1", "In progress", true, None)
                .expect_err("agent")
        ),
        ErrorCode::DorNotMet
    );
    let moved = ws.move_ticket(
        &agent,
        waypoint_api::MoveTicket {
            key: "DEMO-1".into(),
            status: Some("In review".into()),
            after: None,
            before: None,
            force: None,
            reason: None,
        },
    );
    assert_eq!(code(moved.expect_err("board")), ErrorCode::DorNotMet);
    let forced = ws.set_status(&me, "DEMO-1", "In progress", true, None).expect("forced");
    assert_eq!(forced.category, Category::InProgress);
    let last = ws.ticket_activity("DEMO-1").expect("activity").pop().expect("entry");
    assert_eq!(last.payload["forced"], json!(true));

    // Done straight from draft: the DoR too.
    ws.set_status(&agent, "DEMO-1", "To refine", false, None)
        .expect("back to draft");
    assert_eq!(
        code(
            ws.set_status(&agent, "DEMO-1", "Done", false, None)
                .expect_err("done from draft")
        ),
        ErrorCode::DorNotMet
    );
    ws.set_status(&agent, "DEMO-3", "Done", false, None)
        .expect("refined, done");
    // Nor through cancelled: only the ready work and the work in progress met the DoR on the way.
    ws.set_status(&agent, "DEMO-1", "Cancelled", false, Some("Not needed"))
        .expect("cancelled");
    for force in [false, true] {
        assert_eq!(
            code(
                ws.set_status(&agent, "DEMO-1", "Done", force, None)
                    .expect_err("done from cancelled")
            ),
            ErrorCode::DorNotMet
        );
    }
    assert_eq!(
        code(
            ws.set_status(&me, "DEMO-1", "Done", false, None)
                .expect_err("a person too, unforced")
        ),
        ErrorCode::DorNotMet
    );
    ws.set_status(&me, "DEMO-1", "Done", true, None).expect("forced");
    let last = ws.ticket_activity("DEMO-1").expect("activity").pop().expect("entry");
    assert_eq!(last.payload["forced"], json!(true));
    ws.set_status(&me, "DEMO-1", "To refine", false, None)
        .expect("reopened");

    // A blocked ticket never starts, forced or not, whatever the category it comes from.
    for force in [false, true] {
        assert_eq!(
            code(
                ws.set_status(&me, "DEMO-2", "In progress", force, None)
                    .expect_err("blocked")
            ),
            ErrorCode::Blocked
        );
    }
    let patch = TicketPatch {
        blocked_manual: Some(true),
        ..empty_patch()
    };
    ws.update_ticket(&me, "DEMO-3", patch).expect("block");
    assert_eq!(
        code(
            ws.set_status(&me, "DEMO-3", "In progress", false, None)
                .expect_err("by hand")
        ),
        ErrorCode::Blocked
    );

    // A batch asking for a status in progress gets the same checks.
    let mut started = ticket("Started at once");
    started.status = Some("In progress".into());
    assert_eq!(
        code(ws.create_tickets(&agent, "DEMO", vec![started]).expect_err("batch")),
        ErrorCode::DorNotMet
    );
    let mut started = ready_ticket("Refined and started");
    started.status = Some("In progress".into());
    let created = ws.create_tickets(&agent, "DEMO", vec![started]).expect("batch");
    assert_eq!(created[0].category, Category::InProgress);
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
fn only_the_author_edits_a_comment_and_only_a_person_deletes_one() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    ws.create_tickets(&me, "DEMO", vec![ticket("Discussed")])
        .expect("ticket");
    let by_agent = ws
        .add_comment(&agent, "DEMO-1", "Started on it")
        .expect("agent comment");
    let agent_comment = by_agent.comments[0].id.clone();
    let by_me = ws.add_comment(&me, "DEMO-1", "Thanks").expect("my comment");
    let my_comment = by_me
        .comments
        .iter()
        .find(|c| c.body == "Thanks")
        .expect("mine")
        .id
        .clone();

    assert_eq!(
        code(ws.edit_comment(&me, &agent_comment, "Rewritten").expect_err("not mine")),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code(ws.edit_comment(&agent, &agent_comment, " ").expect_err("empty")),
        ErrorCode::ValidationFailed
    );
    let edited = ws.edit_comment(&agent, &agent_comment, "Halfway there").expect("edit");
    let comment = edited.comments.iter().find(|c| c.id == agent_comment).expect("comment");
    assert_eq!(comment.body, "Halfway there");
    assert!(comment.edited_at.is_some());
    assert_eq!(
        code(ws.edit_comment(&me, "no-such-comment", "x").expect_err("unknown")),
        ErrorCode::NotFound
    );

    assert_eq!(
        code(ws.delete_comment(&agent, &agent_comment).expect_err("agent")),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code(ws.delete_comment(&me, &agent_comment).expect_err("not mine")),
        ErrorCode::Forbidden
    );
    let left = ws.delete_comment(&me, &my_comment).expect("delete");
    assert_eq!(left.comments.len(), 1);
    let kinds: Vec<String> = ws
        .ticket_activity("DEMO-1")
        .expect("activity")
        .into_iter()
        .map(|a| a.kind)
        .collect();
    assert!(
        kinds.ends_with(&["comment.edited".into(), "comment.deleted".into()]),
        "{kinds:?}"
    );
}

#[test]
fn links_dependencies_and_checklist_items_come_off_a_ticket() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    let mut second = ticket("Depends");
    second.depends_on = Some(vec!["#1".into()]);
    ws.create_tickets(&me, "DEMO", vec![ticket("Base"), second])
        .expect("tickets");
    let link = |url: &str| ws.add_link(&agent, "DEMO-2", url, waypoint_api::LinkKind::MergeRequest, Some("Fix"));

    // Links: web only, once each, removed by id.
    assert_eq!(
        code(link("javascript:alert(1)").map(|_| ()).expect_err("not web")),
        ErrorCode::ValidationFailed
    );
    let linked = link("https://git.example.com/demo/app/-/merge_requests/4").expect("link");
    assert_eq!(linked.links.len(), 1);
    assert_eq!(
        code(
            link("https://git.example.com/demo/app/-/merge_requests/4")
                .map(|_| ())
                .expect_err("twice")
        ),
        ErrorCode::ValidationFailed
    );
    let unlinked = ws.remove_link(&agent, &linked.links[0].id).expect("unlink");
    assert!(unlinked.links.is_empty());
    assert_eq!(
        code(ws.remove_link(&agent, &linked.links[0].id).expect_err("gone")),
        ErrorCode::NotFound
    );

    // Dependencies: removing one unblocks the ticket.
    assert!(ws.get_ticket("DEMO-2").expect("ticket").is_blocked);
    let freed = ws.remove_dependency(&agent, "DEMO-2", "DEMO-1").expect("remove");
    assert!(freed.depends_on.is_empty() && !freed.is_blocked);
    let before = ws.ticket_activity("DEMO-2").expect("activity").len();
    ws.remove_dependency(&agent, "DEMO-2", "DEMO-1").expect("already gone");
    assert_eq!(
        ws.ticket_activity("DEMO-2").expect("activity").len(),
        before,
        "nothing removed, nothing logged"
    );
    assert_eq!(
        code(ws.remove_dependency(&agent, "DEMO-2", "DEMO-9").expect_err("unknown")),
        ErrorCode::NotFound
    );

    // Checklist items: removed only through the ticket that holds them.
    let with_item = ws
        .add_checklist_item(&agent, "DEMO-2", waypoint_api::ChecklistKind::Criterion, "It works")
        .expect("item");
    let item = with_item.checklist[0].id.clone();
    assert_eq!(
        code(
            ws.remove_checklist_item(&agent, "DEMO-1", &item)
                .expect_err("other ticket")
        ),
        ErrorCode::NotFound
    );
    let emptied = ws.remove_checklist_item(&agent, "DEMO-2", &item).expect("remove");
    assert!(emptied.checklist.is_empty());
}

#[test]
fn only_an_administrator_or_the_person_removes_an_assignee() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    let other_agent = ws.ensure_agent("sample-agent").expect("agent");
    let alex = ws.create_human("alex-example", "Alex Example").expect("member");
    let member = waypoint_core::ActorCtx {
        actor_id: alex.id.clone(),
        kind: waypoint_api::ActorKind::Human,
        is_admin: false,
    };
    let patch = |field: &str, handles: &[&str]| -> TicketPatch {
        serde_json::from_value(json!({ field: handles })).expect("patch")
    };
    let handles = |key: &str| -> Vec<String> {
        let mut found: Vec<String> = ws
            .get_ticket(key)
            .expect("ticket")
            .assignees
            .into_iter()
            .map(|a| a.handle)
            .collect();
        found.sort();
        found
    };
    ws.create_tickets(&me, "DEMO", vec![ready_ticket("Shared"), ready_ticket("Claimed")])
        .expect("tickets");
    // Adding someone else stays open to anyone.
    ws.update_ticket(&agent, "DEMO-1", patch("add_assignees", &["alex-example"]))
        .expect("an agent adds a person");
    ws.update_ticket(
        &member,
        "DEMO-1",
        patch("add_assignees", &["demo-agent", "sam-example"]),
    )
    .expect("a member adds others");
    for (caller, removed) in [
        (&agent, "alex-example"),
        (&member, "demo-agent"),
        (&other_agent, "sam-example"),
    ] {
        assert_eq!(
            code(
                ws.update_ticket(caller, "DEMO-1", patch("remove_assignees", &[removed]))
                    .expect_err("someone else")
            ),
            ErrorCode::Forbidden,
            "{removed}"
        );
    }
    assert_eq!(handles("DEMO-1"), ["alex-example", "demo-agent", "sam-example"]);
    ws.update_ticket(&agent, "DEMO-1", patch("remove_assignees", &["demo-agent"]))
        .expect("an agent leaves");
    ws.update_ticket(&member, "DEMO-1", patch("remove_assignees", &["alex-example"]))
        .expect("a member leaves");
    ws.update_ticket(&agent, "DEMO-1", patch("add_assignees", &["demo-agent"]))
        .expect("back");
    ws.update_ticket(&me, "DEMO-1", patch("remove_assignees", &["demo-agent", "sam-example"]))
        .expect("an administrator removes anyone");
    assert!(handles("DEMO-1").is_empty());

    // A release: by an assignee for themself, or by an administrator for everyone.
    ws.set_status(&me, "DEMO-2", "Ready", false, None).expect("ready");
    ws.claim_ticket(&agent, "DEMO-2").expect("claim");
    for caller in [&member, &other_agent] {
        assert_eq!(
            code(ws.release_ticket(caller, "DEMO-2", None).expect_err("not theirs")),
            ErrorCode::Forbidden
        );
    }
    assert_eq!(ws.get_ticket("DEMO-2").expect("ticket").category, Category::InProgress);
    let released = ws.release_ticket(&agent, "DEMO-2", None).expect("its own claim");
    assert!(released.assignees.is_empty());
    ws.claim_ticket(&agent, "DEMO-2").expect("claim again");
    ws.update_ticket(&member, "DEMO-2", patch("add_assignees", &["alex-example"]))
        .expect("joins");
    let released = ws
        .release_ticket(&me, "DEMO-2", Some("Stuck"))
        .expect("an administrator");
    assert_eq!(released.category, Category::Ready);
    assert!(released.assignees.is_empty(), "no stale claimer");
    ws.claim_ticket(&me, "DEMO-2").expect("claim");
    ws.update_ticket(&member, "DEMO-2", patch("add_assignees", &["alex-example"]))
        .expect("joins");
    ws.release_ticket(&me, "DEMO-2", None).expect("an administrator leaves");
    assert_eq!(handles("DEMO-2"), ["alex-example"]);
}

#[test]
fn work_stacks_on_a_dependency_in_progress_with_a_merge_request_and_finishes_after_it() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    ws.create_tickets(&me, "DEMO", vec![ready_ticket("Parent"), ready_ticket("Stacked")])
        .expect("tickets");
    for key in ["DEMO-1", "DEMO-2"] {
        ws.set_status(&me, key, "Ready", false, None).expect("ready");
    }
    ws.add_dependency(&me, "DEMO-2", "DEMO-1").expect("dependency");
    ws.claim_ticket(&agent, "DEMO-1").expect("parent claimed");

    // In progress without a merge request, the parent still holds the stacked ticket back.
    assert_eq!(
        code(ws.claim_ticket(&agent, "DEMO-2").expect_err("no merge request yet")),
        ErrorCode::Blocked
    );
    ws.add_link(
        &me,
        "DEMO-1",
        "https://git.example.com/demo/1",
        LinkKind::Document,
        None,
    )
    .expect("document");
    assert!(
        ws.get_ticket("DEMO-2").expect("ticket").is_blocked,
        "a document is not a merge request"
    );

    ws.add_link(
        &me,
        "DEMO-1",
        "https://git.example.com/demo/-/merge_requests/1",
        LinkKind::MergeRequest,
        None,
    )
    .expect("merge request");
    let stacked = ws.get_ticket("DEMO-2").expect("ticket");
    assert!(!stacked.is_blocked, "startable once its parent has a merge request");
    let listed = ws
        .list_tickets(&TicketFilter {
            blocked: Some(false),
            ..TicketFilter::default()
        })
        .expect("list");
    assert!(listed.items.iter().any(|t| t.key == "DEMO-2"), "offered as unblocked");
    assert_eq!(
        ws.claim_ticket(&agent, "DEMO-2").expect("claim").category,
        Category::InProgress
    );

    // It is not done before its parent, unless a person forces it.
    match ws.set_status(&agent, "DEMO-2", "Done", true, None) {
        Err(Error::Blocked(message)) => assert!(message.contains("waits for DEMO-1"), "{message}"),
        other => panic!("expected a refusal, got {other:?}"),
    }
    ws.set_status(&me, "DEMO-1", "Done", false, None).expect("parent done");
    ws.set_status(&agent, "DEMO-2", "Done", false, None)
        .expect("stacked done");
}

#[test]
fn a_person_may_force_a_stacked_ticket_done_before_its_parent() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ready_ticket("Parent"), ready_ticket("Stacked")])
        .expect("tickets");
    ws.add_dependency(&me, "DEMO-2", "DEMO-1").expect("dependency");
    assert_eq!(
        code(ws.set_status(&me, "DEMO-2", "Done", false, None).expect_err("unforced")),
        ErrorCode::Blocked
    );
    ws.set_status(&me, "DEMO-2", "Done", true, None).expect("forced");
}
