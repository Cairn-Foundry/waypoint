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
