// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The global configuration: the seed, statuses per category, custom fields, limits and archives.

use std::sync::Arc;

use serde_json::json;
use waypoint_api::{
    Category, DorRule, ErrorCode, FieldType, NewCustomField, NewSelectOption, NewStatus, TicketFilter, TicketPatch,
};
use waypoint_core::{ActorCtx, Error, Workspace};

use super::{code, empty_patch, project, ready_ticket, ticket, workspace};
use crate::SqliteStore;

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
    ws.create_tickets(&me, "SAMPLE", vec![ready_ticket("Under test")])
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

#[test]
fn agents_named_without_latin_letters_stay_apart() {
    use waypoint_core::store::Store;
    let store = Arc::new(SqliteStore::in_memory().expect("store"));
    // An agent recorded by an earlier version, when every such name fell back to the handle `me`.
    store
        .write(&mut |tx| {
            tx.insert_actor(&waypoint_api::Actor {
                id: "legacy-agent".into(),
                kind: waypoint_api::ActorKind::Agent,
                handle: "me".into(),
                display_name: "Демо".into(),
                created_at: "2026-11-02T09:00:00Z".into(),
            })
        })
        .expect("legacy");
    let ws = Workspace::new(store);
    ws.initialize("en", "Sam Example").expect("init");
    let first = ws.ensure_agent("Агент").expect("agent");
    let second = ws.ensure_agent("エージェント").expect("agent");
    assert_ne!(first.actor_id, second.actor_id);
    assert_eq!(ws.ensure_agent("Агент").expect("again").actor_id, first.actor_id);
    assert_eq!(ws.ensure_agent("Демо").expect("legacy").actor_id, "legacy-agent");
    let actors = ws.actors().expect("actors");
    let handle = |id: &str| actors.iter().find(|a| a.id == id).expect("actor").handle.clone();
    assert_ne!(handle(&first.actor_id), handle(&second.actor_id));
    assert_ne!(handle(&first.actor_id), "me");
    assert_eq!(handle("legacy-agent"), "me");
}

#[test]
fn an_import_never_moves_or_archives_a_status_that_holds_tickets() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_status(
        &me,
        NewStatus {
            category: Category::Draft,
            name: "Second draft".into(),
            color: None,
        },
    )
    .expect("status");
    ws.create_tickets(&me, "DEMO", vec![ticket("Held")]).expect("ticket");
    let held = ws.get_ticket("DEMO-1").expect("ticket").status_id;
    let edited = |edit: &dyn Fn(&mut waypoint_api::Status)| {
        let mut file = ws.export_config().expect("export");
        edit(file.statuses.iter_mut().find(|s| s.id == held).expect("status"));
        file
    };
    let moved = ws.import_config(&me, edited(&|s| s.category = Category::Done));
    assert_eq!(code(moved.expect_err("category change")), ErrorCode::Conflict);
    let archived = ws.import_config(&me, edited(&|s| s.archived_at = Some("2026-11-02T09:00:00Z".into())));
    assert_eq!(code(archived.expect_err("archive")), ErrorCode::Conflict);
    assert_eq!(ws.get_ticket("DEMO-1").expect("ticket").category, Category::Draft);
}

#[test]
fn an_import_counts_the_trashed_tickets_a_status_holds() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_status(
        &me,
        NewStatus {
            category: Category::Draft,
            name: "Second draft".into(),
            color: None,
        },
    )
    .expect("status");
    ws.create_tickets(&me, "DEMO", vec![ticket("Trashed")]).expect("ticket");
    let held = ws.get_ticket("DEMO-1").expect("ticket").status_id;
    ws.delete_ticket(&me, "DEMO-1").expect("trash");
    let mut file = ws.export_config().expect("export");
    file.statuses
        .iter_mut()
        .find(|s| s.id == held)
        .expect("status")
        .category = Category::Done;
    assert_eq!(
        code(ws.import_config(&me, file).expect_err("held")),
        ErrorCode::Conflict
    );
    ws.restore_ticket(&me, "DEMO-1").expect("restore");
    assert_eq!(ws.get_ticket("DEMO-1").expect("ticket").category, Category::Draft);
}

#[test]
fn an_import_only_archives_a_field_deleted_elsewhere_that_holds_values_here() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let size = ws
        .create_custom_field(
            &me,
            NewCustomField {
                key: "size".into(),
                name: "Size".into(),
                field_type: FieldType::Text,
                options: None,
                type_ids: None,
                required_for_ready: None,
                show_on_card: None,
            },
        )
        .expect("field");
    // The other workspace deletes the field it never used and exports again.
    let other = Workspace::new(Arc::new(SqliteStore::in_memory().expect("store")));
    other.initialize("en", "Robin Example").expect("init");
    let robin = other.human_ctx().expect("human");
    other
        .import_config(&robin, ws.export_config().expect("export"))
        .expect("import");
    other.delete_custom_field(&robin, &size.id).expect("delete");
    ws.create_tickets(&me, "DEMO", vec![ticket("Sized")]).expect("ticket");
    let mut patch = empty_patch();
    patch.custom_fields = Some([("size".to_owned(), json!("L"))].into());
    ws.update_ticket(&me, "DEMO-1", patch).expect("size");
    ws.import_config(&me, other.export_config().expect("export"))
        .expect("import");
    let config = ws.configuration().expect("config");
    let field = config.custom_fields.iter().find(|f| f.id == size.id).expect("field");
    assert_eq!(field.key, "size");
    assert!(field.archived_at.is_some());
    ws.update_custom_field(&me, &size.id, archived(false))
        .expect("unarchive");
    assert_eq!(
        ws.get_ticket("DEMO-1").expect("ticket").custom_fields["size"],
        json!("L")
    );
}

#[test]
fn an_import_checks_its_settings_and_the_merged_limits() {
    let (ws, me) = workspace();
    let mut file = ws.export_config().expect("export");
    file.settings.stale_ticket_days = 0;
    assert_eq!(
        code(ws.import_config(&me, file).expect_err("zero days")),
        ErrorCode::ValidationFailed
    );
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
    // Ten types in the file, ten in the workspace: seventeen once merged.
    let other = workspace().0;
    let mut file = other.export_config().expect("export");
    let base = file.types[0].clone();
    for n in 0..7 {
        file.types.push(waypoint_api::TicketType {
            id: format!("other-kind-{n}"),
            name: format!("Other kind {n}"),
            ..base.clone()
        });
    }
    assert_eq!(
        code(ws.import_config(&me, file).expect_err("merged limit")),
        ErrorCode::ValidationFailed
    );
    assert_eq!(ws.configuration().expect("config").types.len(), 10);
}

fn draft_status(ws: &Workspace, me: &waypoint_core::ActorCtx, name: &str) -> waypoint_api::Status {
    ws.create_status(
        me,
        NewStatus {
            category: Category::Draft,
            name: name.into(),
            color: None,
        },
    )
    .expect("status")
}

/// The patch of any configuration entry that only archives or restores it.
fn archived<T: serde::de::DeserializeOwned>(value: bool) -> T {
    serde_json::from_value(json!({ "archived": value })).expect("patch")
}

#[test]
fn a_new_status_lands_after_the_archived_ones_of_its_category() {
    let (ws, me) = workspace();
    let parked = draft_status(&ws, &me, "Parked");
    ws.update_status(&me, &parked.id, archived(true)).expect("archive");
    let later = draft_status(&ws, &me, "Later");
    assert!(
        later.position > parked.position,
        "{} after {}",
        later.position,
        parked.position
    );
    let restored = ws.update_status(&me, &parked.id, archived(false)).expect("restore");
    let config = ws.configuration().expect("config");
    let ready = config
        .statuses
        .iter()
        .find(|s| s.category == Category::Ready)
        .expect("ready");
    assert!(restored.position < later.position && later.position < ready.position);
}

#[test]
fn a_restored_field_keeps_the_card_limit_and_options_stay_distinct() {
    let (ws, me) = workspace();
    let text = |n: usize| NewCustomField {
        key: format!("field_{n}"),
        name: format!("Field {n}"),
        field_type: FieldType::Text,
        options: None,
        type_ids: None,
        required_for_ready: None,
        show_on_card: Some(true),
    };
    let mut ids = Vec::new();
    for n in 0..4 {
        ids.push(ws.create_custom_field(&me, text(n)).expect("field").id);
    }
    ws.update_custom_field(&me, &ids[0], archived(true)).expect("archive");
    ws.create_custom_field(&me, text(4)).expect("its place on the card");
    assert_eq!(
        code(
            ws.update_custom_field(&me, &ids[0], archived(false))
                .expect_err("five on the card")
        ),
        ErrorCode::ValidationFailed
    );
    let off_card = serde_json::from_value(json!({ "archived": false, "show_on_card": false })).expect("patch");
    assert!(
        !ws.update_custom_field(&me, &ids[0], off_card)
            .expect("restore")
            .show_on_card
    );

    let select = ws
        .create_custom_field(
            &me,
            NewCustomField {
                key: "size".into(),
                name: "Size".into(),
                field_type: FieldType::Select,
                options: Some(vec![
                    NewSelectOption {
                        name: "A".into(),
                        color: None,
                    },
                    NewSelectOption {
                        name: "B".into(),
                        color: None,
                    },
                ]),
                type_ids: None,
                required_for_ready: None,
                show_on_card: None,
            },
        )
        .expect("select");
    let b = select.options.iter().find(|o| o.name == "B").expect("B");
    let rename = serde_json::from_value(json!({
        "rename_options": [{ "id": b.id, "name": "a", "color": "#71717A" }]
    }))
    .expect("patch");
    assert_eq!(
        code(ws.update_custom_field(&me, &select.id, rename).expect_err("twice")),
        ErrorCode::ValidationFailed
    );
}

#[test]
fn an_import_keeps_the_options_tickets_hold() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let size = ws
        .create_custom_field(
            &me,
            NewCustomField {
                key: "size".into(),
                name: "Size".into(),
                field_type: FieldType::Select,
                options: Some(
                    ["S", "M"]
                        .map(|name| NewSelectOption {
                            name: name.into(),
                            color: None,
                        })
                        .into(),
                ),
                type_ids: None,
                required_for_ready: None,
                show_on_card: None,
            },
        )
        .expect("field");
    let medium = size.options.iter().find(|o| o.name == "M").expect("M").id.clone();
    ws.create_tickets(&me, "DEMO", vec![ticket("Sized")]).expect("ticket");
    let mut patch = empty_patch();
    patch.custom_fields = Some([("size".to_owned(), json!("M"))].into());
    ws.update_ticket(&me, "DEMO-1", patch).expect("size");
    // The file of another workspace: the same names under other ids.
    let file_with = |names: &[&str]| {
        let mut file = ws.export_config().expect("export");
        let field = file.custom_fields.iter_mut().find(|f| f.key == "size").expect("size");
        field.id = "other-size".into();
        field.options = names
            .iter()
            .map(|name| waypoint_api::SelectOption {
                id: format!("other-{name}"),
                name: (*name).into(),
                color: "#71717A".into(),
            })
            .collect();
        file
    };
    ws.import_config(&me, file_with(&["S", "m", "L"])).expect("merge");
    let merged = ws.configuration().expect("config");
    let merged = merged.custom_fields.iter().find(|f| f.key == "size").expect("size");
    assert_eq!(merged.options.len(), 3);
    assert!(merged.options.iter().any(|o| o.id == medium && o.name == "m"));
    assert_eq!(
        ws.get_ticket("DEMO-1").expect("ticket").custom_fields["size"],
        json!(medium)
    );
    assert_eq!(
        code(ws.import_config(&me, file_with(&["S", "L"])).expect_err("M is held")),
        ErrorCode::Conflict
    );
    for bad in [&[][..], &["S", "s"][..], &[" "][..]] {
        assert_eq!(
            code(ws.import_config(&me, file_with(bad)).expect_err("bad options")),
            ErrorCode::ValidationFailed,
            "{bad:?}"
        );
    }
    assert_eq!(
        ws.get_ticket("DEMO-1").expect("ticket").custom_fields["size"],
        json!(medium)
    );
}

fn kind(name: &str) -> waypoint_api::NewTicketType {
    waypoint_api::NewTicketType {
        name: name.into(),
        icon: None,
        color: None,
        template: None,
    }
}

#[test]
fn a_restore_runs_the_checks_of_a_creation() {
    let (ws, me) = workspace();
    // A type: its name taken meanwhile, then the limit of ten.
    let spike = ws.create_ticket_type(&me, kind("Spike")).expect("type");
    ws.update_ticket_type(&me, &spike.id, archived(true)).expect("archive");
    let other = ws.create_ticket_type(&me, kind("spike")).expect("same name");
    assert_eq!(
        code(
            ws.update_ticket_type(&me, &spike.id, archived(false))
                .expect_err("name")
        ),
        ErrorCode::ValidationFailed
    );
    ws.update_ticket_type(&me, &other.id, archived(true)).expect("archive");
    for n in 0..6 {
        ws.create_ticket_type(&me, kind(&format!("Kind {n}"))).expect("type");
    }
    ws.create_ticket_type(&me, kind("Tenth")).expect("tenth");
    assert_eq!(
        code(
            ws.update_ticket_type(&me, &spike.id, archived(false))
                .expect_err("limit")
        ),
        ErrorCode::ValidationFailed
    );
    assert_eq!(
        ws.configuration()
            .expect("config")
            .types
            .iter()
            .filter(|t| t.archived_at.is_none())
            .count(),
        10
    );
    // A status: its name taken meanwhile.
    let parked = draft_status(&ws, &me, "Parked");
    ws.update_status(&me, &parked.id, archived(true)).expect("archive");
    draft_status(&ws, &me, "PARKED");
    assert_eq!(
        code(ws.update_status(&me, &parked.id, archived(false)).expect_err("name")),
        ErrorCode::ValidationFailed
    );
}

/// Settings written before a field existed keep every value they hold; only the missing one defaults.
#[test]
fn settings_missing_a_field_keep_the_others() {
    use waypoint_core::store::Store;
    let store = Arc::new(SqliteStore::in_memory().expect("store"));
    let ws = Workspace::new(store.clone());
    ws.initialize("en", "Sam Example").expect("init");
    let older = json!({ "dor": { "description": false }, "stale_ticket_days": 3 });
    store
        .write(&mut |tx| tx.set_setting("settings", &older))
        .expect("older settings");
    let settings = ws.configuration().expect("config").settings;
    assert!(!settings.dor.description);
    assert!(settings.dor.acceptance_criterion);
    assert_eq!(settings.stale_ticket_days, 3);
    assert_eq!(settings.stale_project_days, 14);
}

#[test]
fn a_category_name_never_resolves_to_another_category() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    ws.create_status(
        &me,
        NewStatus {
            category: Category::Done,
            name: "Draft".into(),
            color: None,
        },
    )
    .expect("a done status named Draft");
    ws.create_tickets(&me, "DEMO", vec![ready_ticket("Named")])
        .expect("ticket");
    ws.set_status(&me, "DEMO-1", "ready", false, None).expect("ready");
    let back = ws.set_status(&me, "DEMO-1", "draft", false, None).expect("draft");
    assert_eq!(back.category, Category::Draft);
    // The seeded status `Done` lives in its own category: `done` still finds it.
    let done = ws.set_status(&me, "DEMO-1", "done", false, None).expect("done");
    let config = ws.configuration().expect("config");
    let status = config.statuses.iter().find(|s| s.id == done.status_id).expect("status");
    assert_eq!((status.category, status.name.as_str()), (Category::Done, "Done"));
    // The name itself still reaches the status.
    let named = ws.set_status(&me, "DEMO-1", "Draft", false, None).expect("by name");
    assert_eq!(named.category, Category::Done);
    assert_ne!(named.status_id, done.status_id);
}

fn label(project: Option<&str>, name: &str) -> waypoint_api::NewLabel {
    waypoint_api::NewLabel {
        project: project.map(str::to_owned),
        name: name.into(),
        color: None,
    }
}

#[test]
fn only_an_administrator_creates_a_label_by_naming_it_on_a_ticket() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    let member = ActorCtx {
        is_admin: false,
        ..me.clone()
    };
    let named = |labels: &[&str]| waypoint_api::NewTicket {
        labels: Some(labels.iter().map(|l| (*l).to_owned()).collect()),
        ..ticket("Tagged")
    };
    let add = |label: &str| -> TicketPatch { serde_json::from_value(json!({ "add_labels": [label] })).expect("patch") };
    for caller in [&agent, &member] {
        assert_eq!(
            code(
                ws.create_tickets(caller, "DEMO", vec![named(&["fresh"])])
                    .expect_err("create")
            ),
            ErrorCode::ValidationFailed
        );
    }
    ws.create_tickets(&me, "DEMO", vec![ticket("Plain")]).expect("ticket");
    for caller in [&agent, &member] {
        assert_eq!(
            code(ws.update_ticket(caller, "DEMO-1", add("fresh")).expect_err("update")),
            ErrorCode::ValidationFailed
        );
    }
    assert!(
        ws.configuration()
            .expect("config")
            .labels
            .iter()
            .all(|l| l.name != "fresh")
    );
    // An existing label stays free to use; the administrator still creates one on the way.
    ws.create_label(&me, label(Some("DEMO"), "known")).expect("label");
    ws.create_tickets(&agent, "DEMO", vec![named(&["known"])])
        .expect("agent names it");
    ws.update_ticket(&member, "DEMO-1", add("known"))
        .expect("member names it");
    ws.update_ticket(&me, "DEMO-1", add("fresh"))
        .expect("administrator creates it");
    assert!(
        ws.configuration()
            .expect("config")
            .labels
            .iter()
            .any(|l| l.name == "fresh")
    );
}

#[test]
fn only_a_person_manages_labels_and_names_stay_distinct() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    for project in [None, Some("DEMO")] {
        assert_eq!(
            code(
                ws.create_label(&agent, label(project, "agent-made"))
                    .expect_err("agent")
            ),
            ErrorCode::Forbidden
        );
    }
    let bug = ws.create_label(&me, label(None, "bug")).expect("global");
    assert_eq!(
        code(ws.create_label(&me, label(None, "Bug")).expect_err("twice")),
        ErrorCode::ValidationFailed
    );
    let local = ws.create_label(&me, label(Some("DEMO"), "Bug")).expect("project label");
    assert!(local.project_id.is_some());
    let rename =
        |name: &str| -> waypoint_api::LabelPatch { serde_json::from_value(json!({ "name": name })).expect("patch") };
    let ui = ws.create_label(&me, label(None, "ui")).expect("ui");
    assert_eq!(
        code(ws.update_label(&me, &ui.id, rename("BUG")).expect_err("taken")),
        ErrorCode::ValidationFailed
    );
    for refused in [
        ws.update_label(&agent, &local.id, rename("agent")).map(|_| ()),
        ws.delete_label(&agent, &local.id),
    ] {
        assert_eq!(code(refused.expect_err("agent")), ErrorCode::Forbidden);
    }
    assert_eq!(
        ws.update_label(&me, &ui.id, rename("frontend")).expect("rename").name,
        "frontend"
    );
    // A label deleted while tickets carry it leaves them, nothing else.
    let tagged = waypoint_api::NewTicket {
        labels: Some(vec![bug.id.clone(), ui.id.clone()]),
        ..ticket("Tagged")
    };
    ws.create_tickets(&me, "DEMO", vec![tagged]).expect("ticket");
    ws.delete_label(&me, &bug.id).expect("delete");
    let left: Vec<String> = ws
        .get_ticket("DEMO-1")
        .expect("ticket")
        .labels
        .into_iter()
        .map(|l| l.name)
        .collect();
    assert_eq!(left, ["frontend"]);
    assert!(
        !ws.configuration()
            .expect("config")
            .labels
            .iter()
            .any(|l| l.id == bug.id)
    );
}

#[test]
fn a_status_moves_only_inside_its_category() {
    let (ws, me) = workspace();
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    let config = ws.configuration().expect("config");
    let named = |name: &str| config.statuses.iter().find(|s| s.name == name).expect(name).id.clone();
    let (progress, review, done) = (named("In progress"), named("In review"), named("Done"));
    let order = || -> Vec<String> {
        let mut statuses = ws.configuration().expect("config").statuses;
        statuses.sort_by(|a, b| a.position.cmp(&b.position));
        statuses.into_iter().map(|s| s.name).collect()
    };
    ws.move_status(&me, &review, None).expect("first of its category");
    assert_eq!(
        order(),
        [
            "Inbox",
            "To refine",
            "Ready",
            "In review",
            "In progress",
            "Done",
            "Cancelled"
        ]
    );
    ws.move_status(&me, &review, Some(&progress)).expect("back after");
    assert_eq!(
        order(),
        [
            "Inbox",
            "To refine",
            "Ready",
            "In progress",
            "In review",
            "Done",
            "Cancelled"
        ]
    );
    let across = ws.move_status(&me, &review, Some(&done));
    assert_eq!(code(across.expect_err("other category")), ErrorCode::ValidationFailed);
    assert_eq!(
        code(ws.move_status(&agent, &review, None).expect_err("agent")),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code(ws.move_status(&me, "no-such-status", None).expect_err("unknown")),
        ErrorCode::NotFound
    );
}

#[test]
fn an_import_points_its_fields_at_the_local_types() {
    let (ws, me) = workspace();
    project(&ws, &me, "DEMO", false);
    let (other, them) = workspace();
    let other_types = other.configuration().expect("config").types;
    let other_bug = other_types.iter().find(|t| t.name == "Bug").expect("bug").clone();
    other
        .create_custom_field(
            &them,
            NewCustomField {
                key: "steps".into(),
                name: "Steps".into(),
                field_type: FieldType::Text,
                options: None,
                type_ids: Some(vec![other_bug.id.clone()]),
                required_for_ready: Some(true),
                show_on_card: None,
            },
        )
        .expect("field");
    ws.import_config(&me, other.export_config().expect("export"))
        .expect("import");
    let config = ws.configuration().expect("config");
    let bug = config.types.iter().find(|t| t.name == "Bug").expect("bug");
    let steps = config.custom_fields.iter().find(|f| f.key == "steps").expect("steps");
    assert_eq!(steps.type_ids, vec![bug.id.clone()]);
    let as_bug = waypoint_api::NewTicket {
        r#type: Some("Bug".into()),
        ..ready_ticket("A bug")
    };
    ws.create_tickets(&me, "DEMO", vec![as_bug, ready_ticket("A task")])
        .expect("tickets");
    match ws.set_status(&me, "DEMO-1", "Ready", false, None).expect_err("steps") {
        Error::DorNotMet(rules) => assert_eq!(rules, [DorRule::RequiredFields]),
        other => panic!("unexpected {other:?}"),
    }
    ws.set_status(&me, "DEMO-2", "Ready", false, None)
        .expect("a task needs no steps");

    // A type neither the file nor the workspace holds is dropped; a field left with none is refused.
    let steps_of = |file: &mut waypoint_api::ConfigFile| {
        file.custom_fields
            .iter_mut()
            .find(|f| f.key == "steps")
            .expect("steps")
            .type_ids
            .clone_from(&vec![other_bug.id.clone(), "no-such-type".into()]);
    };
    let mut file = other.export_config().expect("export");
    steps_of(&mut file);
    ws.import_config(&me, file.clone()).expect("import");
    let fields = ws.configuration().expect("config").custom_fields;
    assert_eq!(
        fields.iter().find(|f| f.key == "steps").expect("steps").type_ids,
        vec![bug.id.clone()]
    );
    file.custom_fields
        .iter_mut()
        .find(|f| f.key == "steps")
        .expect("steps")
        .type_ids = vec!["no-such-type".into()];
    assert_eq!(
        code(ws.import_config(&me, file).expect_err("no known type")),
        ErrorCode::ValidationFailed
    );
}

#[test]
fn a_deleted_field_never_comes_back() {
    let (ws, me) = workspace();
    let field = ws
        .create_custom_field(
            &me,
            NewCustomField {
                key: "notes".into(),
                name: "Notes".into(),
                field_type: FieldType::Text,
                options: None,
                type_ids: None,
                required_for_ready: None,
                show_on_card: None,
            },
        )
        .expect("field");
    ws.delete_custom_field(&me, &field.id).expect("delete");
    for patch in [json!({ "archived": false }), json!({ "name": "Back" })] {
        let patch = serde_json::from_value(patch).expect("patch");
        assert_eq!(
            code(ws.update_custom_field(&me, &field.id, patch).expect_err("deleted")),
            ErrorCode::Conflict
        );
    }
    // Nor through a file that lists it as active.
    let mut file = ws.export_config().expect("export");
    file.custom_fields[0].archived_at = None;
    ws.import_config(&me, file).expect("import");
    let config = ws.configuration().expect("config");
    assert!(config.custom_fields.iter().all(|f| f.archived_at.is_some()));
    // Its key is free again for a new field.
    let again = serde_json::from_value::<NewCustomField>(json!({
        "key": "notes", "name": "Notes again", "field_type": "text"
    }))
    .expect("input");
    ws.create_custom_field(&me, again).expect("a new field");
}

#[test]
fn an_import_runs_the_checks_of_a_creation() {
    let (ws, me) = workspace();
    let card_field = |n: usize| waypoint_api::CustomField {
        id: format!("other-field-{n}"),
        key: format!("field_{n}"),
        name: format!("Field {n}"),
        field_type: FieldType::Text,
        options: Vec::new(),
        type_ids: Vec::new(),
        required_for_ready: false,
        show_on_card: true,
        position: "V".into(),
        archived_at: None,
    };
    let label = |name: &str, color: &str| waypoint_api::Label {
        id: format!("other-{name}"),
        project_id: None,
        name: name.into(),
        color: color.into(),
    };
    type Edit = Box<dyn Fn(&mut waypoint_api::ConfigFile)>;
    let refused: Vec<(&str, Edit)> = vec![
        ("padded status", Box::new(|f| f.statuses[0].name = " Inbox".into())),
        ("empty status", Box::new(|f| f.statuses[0].name = String::new())),
        ("long status", Box::new(|f| f.statuses[0].name = "x".repeat(41))),
        ("status twice", Box::new(|f| f.statuses[1].name = "inbox".into())),
        ("status position", Box::new(|f| f.statuses[1].position = "~".into())),
        (
            "status position zero",
            Box::new(|f| f.statuses[1].position = "V0".into()),
        ),
        ("type color", Box::new(|f| f.types[0].color = "red".into())),
        ("type name", Box::new(|f| f.types[0].name = "  ".into())),
        (
            "type twice",
            Box::new(|f| f.types[1].name = f.types[0].name.to_uppercase()),
        ),
        ("type icon", Box::new(|f| f.types[0].icon = String::new())),
        ("type template", Box::new(|f| f.types[0].template = "x".repeat(20_001))),
        ("type position", Box::new(|f| f.types[0].position = "Z~".into())),
        ("label name", Box::new(move |f| f.labels.push(label(" ", "#71717A")))),
        ("label color", Box::new(move |f| f.labels.push(label("ui", "#12")))),
        (
            "label twice",
            Box::new(move |f| f.labels.extend([label("ui", "#71717A"), label("UI", "#71717A")])),
        ),
        (
            "field name",
            Box::new(move |f| {
                f.custom_fields.push(waypoint_api::CustomField {
                    name: String::new(),
                    ..card_field(0)
                })
            }),
        ),
        (
            "field position",
            Box::new(move |f| {
                f.custom_fields.push(waypoint_api::CustomField {
                    position: "!".into(),
                    ..card_field(0)
                })
            }),
        ),
        (
            "field twice",
            Box::new(move |f| f.custom_fields.extend([card_field(0), card_field(0)])),
        ),
        (
            "five on a card",
            Box::new(move |f| f.custom_fields.extend((0..5).map(card_field))),
        ),
    ];
    let before = ws.export_config().expect("export");
    for (name, edit) in refused {
        let mut file = ws.export_config().expect("export");
        edit(&mut file);
        assert_eq!(
            code(ws.import_config(&me, file).expect_err(name)),
            ErrorCode::ValidationFailed,
            "{name}"
        );
    }
    assert_eq!(ws.export_config().expect("export"), before, "nothing merged");

    // A status named like one of another category merges into a duplicate: refused once merged.
    let mut file = ws.export_config().expect("export");
    let mut twin = file.statuses[0].clone();
    twin.id = "other-status".into();
    twin.category = Category::Done;
    twin.is_default = false;
    file.statuses.push(twin);
    assert_eq!(
        code(ws.import_config(&me, file).expect_err("merged twice")),
        ErrorCode::ValidationFailed
    );

    // Four on a card, a lower-case color and names differing only by case merge into what is there.
    let mut file = ws.export_config().expect("export");
    file.custom_fields.extend((0..4).map(card_field));
    file.labels.push(label("ui", "#abcdef"));
    file.types[0].id = "other-type".into();
    file.types[0].name = file.types[0].name.to_lowercase();
    let types = ws.configuration().expect("config").types.len();
    ws.import_config(&me, file).expect("import");
    let config = ws.configuration().expect("config");
    assert_eq!(config.types.len(), types);
    assert_eq!(
        config.labels.iter().find(|l| l.name == "ui").expect("ui").color,
        "#ABCDEF"
    );
    // A later write still works: no malformed key ever reached the store.
    draft_status(&ws, &me, "Later");
}
