// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Tickets and their keys: batches, the Inbox, moves between projects, order, search, trash, pages.

use serde_json::json;
use waypoint_api::{
    CaptureInput, Category, ErrorCode, MoveTicket, NewMilestone, NewProject, NewTicket, ProjectPatch, TicketFilter,
    TicketPatch,
};

use super::{code, empty_patch, project, ready_ticket, ticket, workspace};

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
fn an_archived_milestone_lets_its_tickets_go_and_takes_no_new_one() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let milestone = ws
        .create_milestone(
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
    let mut held = ticket("Held");
    held.milestone = Some("First".into());
    ws.create_tickets(&me, "DEMO", vec![held]).expect("ticket");
    ws.archive_milestone(&me, &milestone.id, true).expect("archive");
    assert!(ws.get_ticket("DEMO-1").expect("ticket").milestone_id.is_none());
    let back = TicketPatch {
        milestone: Some(Some(milestone.id.clone())),
        ..empty_patch()
    };
    assert_eq!(
        code(ws.update_ticket(&me, "DEMO-1", back).expect_err("archived")),
        ErrorCode::ValidationFailed
    );
}

#[test]
fn an_archived_project_takes_no_capture_and_no_move() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    project(&ws, &me, "SAMPLE", false);
    ws.create_tickets(&me, "SAMPLE", vec![ticket("Elsewhere")])
        .expect("ticket");
    ws.archive_project(&me, "DEMO", true).expect("archive");
    let into_demo = CaptureInput {
        title: "Late idea".into(),
        project: Some("DEMO".into()),
        note: None,
    };
    assert_eq!(
        code(ws.capture(&me, into_demo).expect_err("archived")),
        ErrorCode::Conflict
    );
    let tagged = CaptureInput {
        title: "Late idea #demo".into(),
        project: None,
        note: None,
    };
    assert_eq!(ws.capture(&me, tagged).expect("inbox").key, "INBOX-1");
    let to = TicketPatch {
        project: Some("DEMO".into()),
        ..empty_patch()
    };
    assert_eq!(
        code(ws.update_ticket(&me, "SAMPLE-1", to).expect_err("archived")),
        ErrorCode::Conflict
    );
}

#[test]
fn a_capture_tag_is_a_project_only_when_the_project_exists() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let capture = |title: &str, project: Option<&str>| {
        ws.capture(
            &me,
            CaptureInput {
                title: title.into(),
                project: project.map(Into::into),
                note: None,
            },
        )
        .expect("capture")
    };
    let loose = capture("Look into #perf regression", None);
    assert_eq!(loose.key, "INBOX-1");
    assert_eq!(loose.title, "Look into #perf regression");
    let chosen = capture("Ask #demo about #ui", Some("DEMO"));
    assert_eq!(chosen.key, "DEMO-1");
    assert_eq!(
        chosen.title, "Ask #demo about #ui",
        "a chosen project leaves the title whole"
    );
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
fn a_move_after_nothing_goes_on_top_and_before_nothing_at_the_bottom() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ticket("A"), ticket("B"), ticket("C")])
        .expect("tickets");
    let place = |key: &str, after: Option<Option<&str>>, before: Option<Option<&str>>| {
        ws.move_ticket(
            &me,
            MoveTicket {
                key: key.into(),
                status: None,
                after: after.map(|k| k.map(str::to_owned)),
                before: before.map(|k| k.map(str::to_owned)),
                force: None,
                reason: None,
            },
        )
        .expect("move")
        .position
    };
    let position = |key: &str| ws.get_ticket(key).expect("ticket").position;
    let top = place("DEMO-3", Some(None), None);
    assert!(top < position("DEMO-1"), "{top} on top of {}", position("DEMO-1"));
    let bottom = place("DEMO-3", None, Some(None));
    assert!(bottom > position("DEMO-2"), "{bottom} under {}", position("DEMO-2"));
    let top = place("DEMO-2", Some(None), None);
    assert!(top < position("DEMO-1"));
    // Both ends open: the end of the column, where a change of status puts a ticket.
    let end = place("DEMO-2", Some(None), Some(None));
    assert!(end > position("DEMO-3"));
}

#[test]
fn a_move_takes_its_neighbours_in_its_own_column_and_keeps_the_trashed_ones_apart() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    project(&ws, &me, "SAMPLE", false);
    ws.create_tickets(&me, "DEMO", vec![ticket("A"), ticket("B"), ticket("C")])
        .expect("tickets");
    ws.create_tickets(&me, "SAMPLE", vec![ticket("Elsewhere")])
        .expect("ticket");
    let place = |key: &str, after: Option<Option<&str>>, before: Option<Option<&str>>| {
        ws.move_ticket(
            &me,
            MoveTicket {
                key: key.into(),
                status: None,
                after: after.map(|k| k.map(str::to_owned)),
                before: before.map(|k| k.map(str::to_owned)),
                force: None,
                reason: None,
            },
        )
    };
    for (after, before) in [
        (Some(Some("SAMPLE-1")), None),
        (None, Some(Some("DEMO-3"))),
        (Some(Some("DEMO-1")), Some(Some("SAMPLE-1"))),
    ] {
        assert_eq!(
            code(place("DEMO-3", after, before).expect_err("foreign neighbour")),
            ErrorCode::ValidationFailed,
            "{after:?} {before:?}"
        );
    }
    ws.set_status(&me, "DEMO-2", "Cancelled", false, Some("Not needed"))
        .expect("cancel");
    assert_eq!(
        code(place("DEMO-1", Some(Some("DEMO-2")), None).expect_err("another status")),
        ErrorCode::ValidationFailed
    );
    // A trashed ticket keeps its place: a move to the bottom goes under it, so its restore ties with nobody.
    ws.delete_ticket(&me, "DEMO-3").expect("trash");
    place("DEMO-1", None, Some(None)).expect("bottom");
    ws.restore_ticket(&me, "DEMO-3").expect("restore");
    let position = |key: &str| ws.get_ticket(key).expect("ticket").position;
    assert!(position("DEMO-1") > position("DEMO-3"));
}

#[test]
fn a_move_cancels_with_its_reason_and_takes_its_place_at_once() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ticket("A"), ticket("B")])
        .expect("tickets");
    ws.set_status(&me, "DEMO-1", "Cancelled", false, Some("Not needed"))
        .expect("cancel");
    let moved = ws
        .move_ticket(
            &me,
            MoveTicket {
                key: "DEMO-2".into(),
                status: Some("Cancelled".into()),
                after: None,
                before: Some(Some("DEMO-1".into())),
                force: None,
                reason: Some("Done elsewhere".into()),
            },
        )
        .expect("move");
    assert_eq!(moved.category, Category::Cancelled);
    assert!(moved.position < ws.get_ticket("DEMO-1").expect("ticket").position);
    assert_eq!(moved.comments.last().expect("comment").body, "Done elsewhere");
}

#[test]
fn moves_keep_their_order() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ticket("A"), ticket("B"), ready_ticket("C")])
        .expect("tickets");
    ws.move_ticket(
        &me,
        MoveTicket {
            key: "DEMO-3".into(),
            status: None,
            after: Some(None),
            before: Some(Some("DEMO-1".into())),
            force: None,
            reason: None,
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
            reason: None,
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
            reason: None,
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
fn tickets_created_ready_line_up_in_their_column() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", true);
    for title in ["First", "Second"] {
        let mut ready = super::ready_ticket(title);
        ready.status = Some("Ready".into());
        ws.create_tickets(&me, "DEMO", vec![ready]).expect("ready ticket");
    }
    let first = ws.get_ticket("DEMO-1").expect("first");
    let second = ws.get_ticket("DEMO-2").expect("second");
    assert_eq!(first.category, Category::Ready);
    assert!(
        first.position < second.position,
        "{} then {}",
        first.position,
        second.position
    );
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

/// Every write of a ticket sets its title and description: the full-text index is rewritten only when
/// one of them really changes, not on each move, priority or reorder.
#[test]
fn the_search_index_is_rewritten_only_when_the_text_changes() {
    let store = std::sync::Arc::new(crate::SqliteStore::in_memory().expect("store"));
    let ws = waypoint_core::Workspace::new(store.clone());
    ws.initialize("en", "Sam Example").expect("init");
    let me = ws.human_ctx().expect("human");
    project(&ws, &me, "DEMO", false);
    let mut described = ticket("Order queue");
    described.description = Some("Tables lose patience over time".into());
    ws.create_tickets(&me, "DEMO", vec![described]).expect("tickets");
    let index = || -> Vec<(i64, Vec<u8>)> {
        let connection = store.writer.lock().expect("writer");
        let mut statement = connection
            .prepare("SELECT id, block FROM ticket_fts_data ORDER BY id")
            .expect("index");
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .expect("index")
            .collect::<rusqlite::Result<_>>()
            .expect("index")
    };
    let before = index();
    ws.update_ticket(
        &me,
        "DEMO-1",
        serde_json::from_value(json!({ "priority": "high" })).expect("patch"),
    )
    .expect("priority");
    assert_eq!(index(), before, "the text did not change");
    ws.update_ticket(
        &me,
        "DEMO-1",
        serde_json::from_value(json!({ "title": "Kitchen queue" })).expect("patch"),
    )
    .expect("title");
    assert_ne!(index(), before);
    let found = ws.search("kitchen", false, 10).expect("search");
    assert_eq!(found.iter().map(|t| t.key.as_str()).collect::<Vec<_>>(), ["DEMO-1"]);
    assert!(ws.search("order", false, 10).expect("search").is_empty());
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
    // A ticket out of the trash has nothing to come back from: no new date, no false entry.
    let restored = ws.get_ticket("DEMO-1").expect("ticket");
    let entries = ws.ticket_activity("DEMO-1").expect("activity").len();
    assert_eq!(
        code(ws.restore_ticket(&me, "DEMO-1").expect_err("not in the trash")),
        ErrorCode::Conflict
    );
    assert_eq!(ws.get_ticket("DEMO-1").expect("ticket").updated_at, restored.updated_at);
    assert_eq!(ws.ticket_activity("DEMO-1").expect("activity").len(), entries);
    ws.delete_ticket(&me, "DEMO-1").expect("delete");
    assert_eq!(ws.empty_trash(&me).expect("empty"), 1);
    assert_eq!(code(ws.get_ticket("DEMO-1").expect_err("gone")), ErrorCode::NotFound);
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
    // A cursor at the edge of the integer range ends the list instead of overflowing.
    let beyond = ws
        .list_tickets(&TicketFilter {
            limit: Some(10),
            cursor: Some(usize::MAX.to_string()),
            ..TicketFilter::default()
        })
        .expect("page");
    assert!(beyond.items.is_empty() && beyond.next_cursor.is_none());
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
fn removing_a_label_by_name_takes_the_one_the_ticket_carries() {
    let (ws, me) = workspace();
    project(&ws, &me, "SAMPLE", false);
    project(&ws, &me, "DEMO", false);
    let labelled = |labels: &[&str]| NewTicket {
        labels: Some(labels.iter().map(|l| (*l).to_owned()).collect()),
        ..ticket("Labelled")
    };
    ws.create_tickets(&me, "SAMPLE", vec![labelled(&["bug"])])
        .expect("sample");
    ws.create_tickets(&me, "DEMO", vec![labelled(&["bug"])]).expect("demo");
    let remove = |names: &[&str]| TicketPatch {
        remove_labels: Some(names.iter().map(|l| (*l).to_owned()).collect()),
        ..empty_patch()
    };
    let before = ws.ticket_activity("DEMO-1").expect("activity").len();
    ws.update_ticket(&me, "DEMO-1", remove(&["never-there"]))
        .expect("no-op");
    assert_eq!(
        ws.ticket_activity("DEMO-1").expect("activity").len(),
        before,
        "nothing removed, nothing logged"
    );
    let updated = ws.update_ticket(&me, "DEMO-1", remove(&["Bug"])).expect("remove");
    assert!(updated.labels.is_empty(), "{:?}", updated.labels);
    assert_eq!(ws.get_ticket("SAMPLE-1").expect("sample").labels.len(), 1);
}

#[test]
fn a_former_key_shared_by_two_projects_goes_to_neither() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    project(&ws, &me, "SAMPLE", false);
    ws.create_tickets(&me, "DEMO", vec![ticket("First"), ticket("Traveller")])
        .expect("tickets");
    ws.create_tickets(&me, "SAMPLE", vec![ticket("Sample one")])
        .expect("ticket");
    let to = TicketPatch {
        project: Some("SAMPLE".into()),
        ..empty_patch()
    };
    ws.update_ticket(&me, "DEMO-2", to).expect("move");
    let rename = |key: &str| ProjectPatch {
        key: Some(key.into()),
        ..serde_json::from_value(json!({})).expect("patch")
    };
    ws.update_project(&me, "DEMO", rename("OLD")).expect("rename");
    // SAMPLE holds one DEMO- alias, OLD holds the others: DEMO-1 must keep leading to OLD-1.
    let taken = ws.update_project(&me, "SAMPLE", rename("DEMO"));
    assert_eq!(code(taken.expect_err("shared key")), ErrorCode::ValidationFailed);
    assert_eq!(ws.get_ticket("DEMO-1").expect("old key").key, "OLD-1");
}

/// A ticket moved from DEMO keeps the alias DEMO-1; the project it went to may not become DEMO when its
/// own number 1 is another ticket, or DEMO-1 would lead there.
#[test]
fn a_key_whose_old_alias_disagrees_with_the_numbers_is_refused() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    project(&ws, &me, "SAMPLE", false);
    ws.create_tickets(&me, "SAMPLE", vec![ticket("Sample one")])
        .expect("ticket");
    ws.create_tickets(&me, "DEMO", vec![ticket("Traveller")])
        .expect("ticket");
    let to = TicketPatch {
        project: Some("SAMPLE".into()),
        ..empty_patch()
    };
    assert_eq!(ws.update_ticket(&me, "DEMO-1", to).expect("move").key, "SAMPLE-2");
    let rename = |key: &str| ProjectPatch {
        key: Some(key.into()),
        ..serde_json::from_value(json!({})).expect("patch")
    };
    ws.update_project(&me, "DEMO", rename("OLD"))
        .expect("rename the empty project");
    let taken = ws.update_project(&me, "SAMPLE", rename("DEMO"));
    assert_eq!(
        code(taken.expect_err("DEMO-1 would change")),
        ErrorCode::ValidationFailed
    );
    assert_eq!(ws.get_ticket("DEMO-1").expect("alias").title, "Traveller");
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

/// A status archived while a ticket sat in the trash never swallows it on restore.
#[test]
fn a_ticket_restored_from_an_archived_status_lands_in_its_category_default() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let parked = ws
        .create_status(
            &me,
            waypoint_api::NewStatus {
                category: Category::Draft,
                name: "Parked".into(),
                color: None,
            },
        )
        .expect("status");
    ws.create_tickets(&me, "DEMO", vec![ticket("Parked work")])
        .expect("ticket");
    ws.set_status(&me, "DEMO-1", "Parked", false, None).expect("parked");
    ws.delete_ticket(&me, "DEMO-1").expect("delete");
    ws.update_status(
        &me,
        &parked.id,
        serde_json::from_value(json!({ "archived": true })).expect("patch"),
    )
    .expect("archive");
    let restored = ws.restore_ticket(&me, "DEMO-1").expect("restore");
    let config = ws.configuration().expect("config");
    let draft = config
        .statuses
        .iter()
        .find(|s| s.category == Category::Draft && s.is_default)
        .expect("default draft");
    assert_eq!(restored.status_id, draft.id);
    assert_eq!(restored.category, Category::Draft);
}

/// A ticket in the trash keeps its place: a ticket created meanwhile never takes the same one.
#[test]
fn a_restored_ticket_never_shares_a_position() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_tickets(&me, "DEMO", vec![ticket("First"), ticket("Second")])
        .expect("tickets");
    ws.delete_ticket(&me, "DEMO-2").expect("delete");
    let third = ws.create_tickets(&me, "DEMO", vec![ticket("Third")]).expect("third");
    let second = ws.restore_ticket(&me, "DEMO-2").expect("restore");
    assert_ne!(second.position, third[0].position);
    let first = ws.get_ticket("DEMO-1").expect("first");
    assert!(first.position < second.position && second.position < third[0].position);
}
