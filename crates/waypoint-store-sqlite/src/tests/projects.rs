// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Projects, their repositories and their milestones.

use std::collections::BTreeMap;

use serde_json::json;
use waypoint_api::{ErrorCode, FieldType, MilestonePatch, NewCustomField, NewMilestone, TicketPatch};

use super::{code, empty_patch, project, ticket, workspace};

fn milestone(name: &str, start: Option<&str>, target: Option<&str>) -> NewMilestone {
    NewMilestone {
        project: "DEMO".into(),
        name: name.into(),
        goal: None,
        start_date: start.map(str::to_owned),
        target_date: target.map(str::to_owned),
    }
}

fn milestone_patch(value: serde_json::Value) -> MilestonePatch {
    serde_json::from_value(value).expect("patch")
}

/// Any input type, from the JSON an entry point would send.
fn from<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> T {
    serde_json::from_value(value).expect("input")
}

#[test]
fn a_project_and_its_repositories_get_the_same_checks_everywhere() {
    let (ws, me) = workspace();
    let long_icon = "i".repeat(41);
    let refused = ws
        .create_project(&me, from(json!({ "key": "DEMO", "name": "Demo", "icon": long_icon })))
        .expect_err("icon");
    assert_eq!(code(refused), ErrorCode::ValidationFailed);
    let twice = json!([
        { "name": "demo-app", "remote_url": "https://git.example.com/demo/app.git" },
        { "name": "Demo-App", "remote_url": "https://git.example.com/demo/other.git" },
    ]);
    let refused = ws
        .create_project(
            &me,
            from(json!({ "key": "DEMO", "name": "Demo", "repositories": twice })),
        )
        .expect_err("same name twice");
    assert_eq!(code(refused), ErrorCode::ValidationFailed);
    assert!(ws.list_projects(true).expect("projects").is_empty());

    // Eighty accented letters are eighty characters, wherever the name is given.
    let accented = "é".repeat(80);
    let created = ws
        .create_project(
            &me,
            from(json!({
                "key": "DEMO",
                "name": "Demo",
                "repositories": [{ "name": accented, "remote_url": "https://git.example.com/demo/app.git" }],
            })),
        )
        .expect("project");
    assert_eq!(created.icon, "folder");
    let other = ws
        .add_repository(
            &me,
            "DEMO",
            from(json!({ "name": "demo-docs", "remote_url": "https://git.example.com/demo/docs.git" })),
        )
        .expect("second repository");
    let renamed = ws.update_repository(&me, &other.id, from(json!({ "name": accented.to_uppercase() })));
    assert_eq!(code(renamed.expect_err("duplicate name")), ErrorCode::ValidationFailed);
    let too_long = ws.update_repository(&me, &other.id, from(json!({ "name": "é".repeat(81) })));
    assert_eq!(code(too_long.expect_err("81 characters")), ErrorCode::ValidationFailed);
    let empty_branch = ws.update_repository(&me, &other.id, from(json!({ "default_branch": " " })));
    assert_eq!(code(empty_branch.expect_err("branch")), ErrorCode::ValidationFailed);
}

#[test]
fn dates_are_stored_only_in_their_canonical_form() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    for loose in ["2026-1-5", "+2026-01-05", "2026-01-5"] {
        let refused = ws
            .create_milestone(&me, milestone("Loose", Some(loose), None))
            .expect_err(loose);
        assert_eq!(code(refused), ErrorCode::ValidationFailed, "{loose}");
    }
    let first = ws
        .create_milestone(&me, milestone("First", Some(" 2026-01-05 "), Some("2026-02-01")))
        .expect("milestone");
    assert_eq!(first.start_date.as_deref(), Some("2026-01-05"));
    let refused = ws
        .update_milestone(&me, &first.id, milestone_patch(json!({ "target_date": "2026-2-1" })))
        .expect_err("loose target");
    assert_eq!(code(refused), ErrorCode::ValidationFailed);

    ws.create_custom_field(
        &me,
        NewCustomField {
            key: "due".into(),
            name: "Due".into(),
            field_type: FieldType::Date,
            options: None,
            type_ids: None,
            required_for_ready: None,
            show_on_card: None,
        },
    )
    .expect("field");
    ws.create_tickets(&me, "DEMO", vec![ticket("Dated")]).expect("ticket");
    let with_due = |date: &str| TicketPatch {
        custom_fields: Some(BTreeMap::from([("due".to_owned(), json!(date))])),
        ..empty_patch()
    };
    let refused = ws
        .update_ticket(&me, "DEMO-1", with_due("2026-1-5"))
        .expect_err("loose due");
    assert_eq!(code(refused), ErrorCode::ValidationFailed);
    let dated = ws.update_ticket(&me, "DEMO-1", with_due(" 2026-01-05")).expect("due");
    assert_eq!(dated.custom_fields.get("due"), Some(&json!("2026-01-05")));
}

#[test]
fn a_restored_milestone_never_shares_an_active_name() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let first = ws
        .create_milestone(&me, milestone("Beta", None, None))
        .expect("milestone");
    ws.archive_milestone(&me, &first.id, true).expect("archive");
    let second = ws
        .create_milestone(&me, milestone("beta", None, None))
        .expect("same name");
    assert_eq!(
        code(ws.archive_milestone(&me, &first.id, false).expect_err("name")),
        ErrorCode::ValidationFailed
    );
    ws.archive_milestone(&me, &second.id, true).expect("archive");
    let back = ws.archive_milestone(&me, &first.id, false).expect("restore");
    assert!(back.archived_at.is_none());
}

#[test]
fn repositories_are_added_edited_and_removed_from_their_tickets() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", true);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    // The single repository of a project is the default target of its tickets.
    let created = ws
        .create_tickets(&me, "DEMO", vec![ticket("Targeted")])
        .expect("ticket");
    let app = created[0].repository.clone().expect("default target");
    let docs = ws
        .add_repository(
            &agent,
            "DEMO",
            from(json!({ "name": "demo-docs", "remote_url": " https://git.example.com/demo/docs.git " })),
        )
        .expect("added");
    assert_eq!(
        (docs.remote_url.as_str(), docs.default_branch.as_str()),
        ("https://git.example.com/demo/docs.git", "main")
    );
    let refused = ws.add_repository(
        &me,
        "DEMO",
        from(json!({ "name": "DEMO-DOCS", "remote_url": "https://git.example.com/demo/x.git" })),
    );
    assert_eq!(code(refused.expect_err("same name")), ErrorCode::ValidationFailed);
    let missing = ws.add_repository(&me, "SAMPLE", from(json!({ "name": "x", "remote_url": "" })));
    assert_eq!(code(missing.expect_err("no project")), ErrorCode::NotFound);

    let edited = ws
        .update_repository(
            &me,
            &docs.id,
            from(json!({ "default_branch": "trunk", "local_path": "/tmp/demo-docs" })),
        )
        .expect("edit");
    assert_eq!(edited.default_branch, "trunk");
    assert_eq!(edited.local_path.as_deref(), Some("/tmp/demo-docs"));
    let cleared = ws
        .update_repository(&me, &docs.id, from(json!({ "local_path": null })))
        .expect("clear path");
    assert!(cleared.local_path.is_none());
    let unknown = ws.update_repository(&me, "no-such-repository", from(json!({ "name": "x" })));
    assert_eq!(code(unknown.expect_err("unknown")), ErrorCode::NotFound);

    assert_eq!(
        code(ws.remove_repository(&agent, &app.id).expect_err("agent")),
        ErrorCode::Forbidden
    );
    ws.remove_repository(&me, &app.id).expect("remove");
    assert!(ws.get_ticket("DEMO-1").expect("ticket").repository.is_none());
    let names: Vec<String> = ws
        .get_project("DEMO")
        .expect("project")
        .project
        .repositories
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(names, ["demo-docs"]);
    assert_eq!(
        code(ws.remove_repository(&me, &app.id).expect_err("gone")),
        ErrorCode::NotFound
    );
}

#[test]
fn milestones_move_within_their_project() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    project(&ws, &me, "SAMPLE", false);
    let ids: Vec<String> = ["Alpha", "Beta", "Gamma"]
        .iter()
        .map(|name| ws.create_milestone(&me, milestone(name, None, None)).expect(name).id)
        .collect();
    let order = || -> Vec<String> {
        ws.list_milestones(Some("DEMO"))
            .expect("milestones")
            .into_iter()
            .map(|m| m.name)
            .collect()
    };
    ws.move_milestone(&me, &ids[2], None).expect("first");
    assert_eq!(order(), ["Gamma", "Alpha", "Beta"]);
    ws.move_milestone(&me, &ids[0], Some(&ids[1])).expect("after beta");
    assert_eq!(order(), ["Gamma", "Beta", "Alpha"]);
    let elsewhere = ws
        .create_milestone(
            &me,
            NewMilestone {
                project: "SAMPLE".into(),
                ..milestone("Other", None, None)
            },
        )
        .expect("sample milestone");
    let refused = ws.move_milestone(&me, &ids[0], Some(&elsewhere.id));
    assert_eq!(code(refused.expect_err("other project")), ErrorCode::ValidationFailed);
    let unknown = ws.move_milestone(&me, "no-such-milestone", None);
    assert_eq!(code(unknown.expect_err("unknown")), ErrorCode::NotFound);
    assert_eq!(order(), ["Gamma", "Beta", "Alpha"]);
}

#[test]
fn a_project_patch_that_changes_nothing_leaves_no_entry() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let current = ws.get_project("DEMO").expect("project").project;
    let patch =
        |value: serde_json::Value| -> waypoint_api::ProjectPatch { serde_json::from_value(value).expect("patch") };
    let last = ws.last_activity_id().expect("last");
    for idle in [
        json!({}),
        json!({ "key": "demo", "name": current.name, "description": current.description }),
        json!({ "color": current.color.to_lowercase(), "icon": current.icon, "is_favorite": current.is_favorite }),
        json!({ "default_type_id": null }),
    ] {
        ws.update_project(&me, "DEMO", patch(idle.clone())).expect("idle");
        assert_eq!(ws.last_activity_id().expect("last"), last, "{idle}");
    }
    ws.update_project(&me, "DEMO", patch(json!({ "is_favorite": true })))
        .expect("favorite");
    let events = ws.activity_since(last, 10).expect("since");
    assert_eq!(
        events.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
        ["project.updated"]
    );
}
