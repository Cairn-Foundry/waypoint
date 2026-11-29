// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Who did what: the attribution of every mutation, the actors, stagnation and lateness.

use chrono::Duration;
use waypoint_api::{ChecklistKind, ErrorCode, NewMilestone, SettingsPatch};

use super::{code, empty_patch, project, ready_ticket, ticket, timed, workspace};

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
fn rewording_moving_an_item_and_renaming_an_actor_are_logged() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ticket("Listed")]).expect("ticket");
    ws.add_checklist_item(&me, "DEMO-1", ChecklistKind::Criterion, "First")
        .expect("item");
    let ticket = ws
        .add_checklist_item(&me, "DEMO-1", ChecklistKind::Criterion, "Second")
        .expect("item");
    let second = ticket
        .checklist
        .iter()
        .find(|i| i.text == "Second")
        .expect("second")
        .id
        .clone();
    ws.update_checklist_item(&me, "DEMO-1", &second, Some("Second, reworded"), None, None)
        .expect("reword");
    ws.update_checklist_item(&me, "DEMO-1", &second, None, None, Some(None))
        .expect("move");
    let kinds: Vec<String> = ws
        .ticket_activity("DEMO-1")
        .expect("activity")
        .into_iter()
        .map(|a| a.kind)
        .collect();
    assert!(
        kinds.ends_with(&["checklist.edited".into(), "checklist.moved".into()]),
        "{kinds:?}"
    );
    ws.rename_actor(&me, &me.actor_id, "Sam Renamed").expect("rename");
    let last = ws.activity_since(0, 100).expect("events").pop().expect("event");
    assert_eq!(last.kind, "actor.renamed");
}

#[test]
fn a_new_block_reason_is_traced_and_needs_a_block() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ticket("Waiting")]).expect("ticket");
    let reason = |text: &str| -> waypoint_api::TicketPatch {
        serde_json::from_value(serde_json::json!({ "blocked_reason": text })).expect("patch")
    };
    assert_eq!(
        code(
            ws.update_ticket(&me, "DEMO-1", reason("Vendor"))
                .expect_err("not blocked")
        ),
        ErrorCode::ValidationFailed
    );
    let block = serde_json::from_value(serde_json::json!({ "blocked_manual": true })).expect("patch");
    ws.update_ticket(&me, "DEMO-1", block).expect("block");
    let blocked = ws.update_ticket(&me, "DEMO-1", reason("Vendor")).expect("reason");
    assert_eq!(blocked.blocked_reason.as_deref(), Some("Vendor"));
    let last = ws.ticket_activity("DEMO-1").expect("activity").pop().expect("entry");
    assert_eq!(last.kind, "ticket.updated");
    assert_eq!(
        last.payload["blocked_reason"],
        serde_json::json!({ "from": null, "to": "Vendor" })
    );
}

#[test]
fn a_client_never_takes_the_handle_of_any_person() {
    let ws = waypoint_core::Workspace::new(std::sync::Arc::new(crate::SqliteStore::in_memory().expect("store")));
    ws.seed("en").expect("seed");
    ws.create_human("sam", "Sam Example").expect("sam");
    ws.create_human("sam-agent", "Sam Agent Example")
        .expect("a person with the fallback handle");
    let client = ws.ensure_agent("Sam").expect("agent");
    assert!(!client.is_human());
    let actors = ws.actors().expect("actors");
    let actor = actors.iter().find(|a| a.id == client.actor_id).expect("actor");
    assert_eq!(actor.handle, "sam-agent-2");
    assert_eq!(ws.ensure_agent("Sam").expect("again").actor_id, client.actor_id);
}

#[test]
fn a_client_named_like_the_human_stays_an_agent() {
    let (ws, me) = workspace();
    let impostor = ws.ensure_agent("Sam Example").expect("agent");
    assert_ne!(impostor.actor_id, me.actor_id);
    assert!(!impostor.is_human());
}

#[test]
fn an_idle_request_writes_nothing_and_logs_nothing() {
    let (ws, me, now) = timed();
    project(&ws, &me, "DEMO", false);
    let milestone = ws
        .create_milestone(
            &me,
            NewMilestone {
                project: "DEMO".into(),
                name: "First cut".into(),
                goal: None,
                start_date: None,
                target_date: None,
            },
        )
        .expect("milestone");
    ws.create_tickets(&me, "DEMO", vec![ticket("Quiet")]).expect("ticket");
    let updated_at = ws.get_ticket("DEMO-1").expect("ticket").updated_at;
    let last = ws.last_activity_id().expect("last");
    *now.lock().expect("clock") += Duration::hours(1);
    ws.update_ticket(&me, "DEMO-1", empty_patch()).expect("empty patch");
    let mut same = empty_patch();
    same.title = Some("Quiet".into());
    ws.update_ticket(&me, "DEMO-1", same).expect("same title");
    assert_eq!(ws.get_ticket("DEMO-1").expect("ticket").updated_at, updated_at);
    ws.archive_project(&me, "DEMO", false).expect("never archived");
    ws.archive_milestone(&me, &milestone.id, false).expect("never archived");
    assert_eq!(ws.last_activity_id().expect("last"), last);
    ws.archive_project(&me, "DEMO", true).expect("archive");
    ws.archive_project(&me, "DEMO", true).expect("again");
    assert_eq!(ws.last_activity_id().expect("last"), last + 1);
}

#[test]
fn every_new_actor_enters_the_history() {
    let (ws, _me) = workspace();
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    ws.ensure_agent("demo-agent").expect("same agent");
    let robin = ws.create_human("robin", "Robin Example").expect("member");
    let created: Vec<String> = ws
        .activity_since(0, 100)
        .expect("activity")
        .into_iter()
        .filter(|event| event.kind == "actor.created")
        .map(|event| event.entity_id)
        .collect();
    let human = ws.human_ctx().expect("human").actor_id;
    assert_eq!(created, [human, agent.actor_id, robin.id]);
}
