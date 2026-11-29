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
