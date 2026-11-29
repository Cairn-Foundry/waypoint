// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The export of an invented workspace, compared byte for byte with the files in `tests/golden/`.
//!
//! `WAYPOINT_UPDATE_GOLDEN=1 cargo test -p waypoint-export` rewrites them after a deliberate change.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use chrono::{DateTime, Duration, Utc};
use serde_json::json;
use waypoint_api::{
    CaptureInput, ChecklistKind, FieldType, LinkKind, NewCustomField, NewLabel, NewMilestone, NewProject,
    NewRepository, NewSelectOption, NewTicket,
};
use waypoint_core::Workspace;
use waypoint_export::{ExportOptions, export, render};
use waypoint_store_sqlite::SqliteStore;

fn ticket(title: &str) -> NewTicket {
    serde_json::from_value(json!({ "title": title })).expect("ticket")
}

/// A workspace whose clock moves one minute per reading, so every timestamp is reproducible.
fn fixture() -> Workspace {
    let tick = Arc::new(AtomicI64::new(0));
    let start = DateTime::parse_from_rfc3339("2026-11-02T09:00:00Z")
        .expect("time")
        .with_timezone(&Utc);
    let clock = move || -> DateTime<Utc> { start + Duration::minutes(tick.fetch_add(1, Ordering::SeqCst)) };
    let ws = Workspace::with_clock(Arc::new(SqliteStore::in_memory().expect("store")), Arc::new(clock));
    ws.initialize("en", "Sam Example").expect("init");
    let me = ws.human_ctx().expect("human");
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    ws.create_project(
        &me,
        NewProject {
            key: "DEMO".into(),
            name: "Demo Kitchen".into(),
            description: Some("A cooking game made up for the tests.".into()),
            color: Some("#0EA5E9".into()),
            icon: None,
            repositories: Some(vec![NewRepository {
                name: "demo-game".into(),
                remote_url: "https://git.example.com/demo/game.git".into(),
                local_path: None,
                default_branch: None,
            }]),
        },
    )
    .expect("project");
    ws.create_project(
        &me,
        NewProject {
            key: "OLD".into(),
            name: "Old sample".into(),
            description: None,
            color: Some("#8B5CF6".into()),
            icon: None,
            repositories: None,
        },
    )
    .expect("old");
    ws.create_milestone(
        &me,
        NewMilestone {
            project: "DEMO".into(),
            name: "First cut".into(),
            goal: Some("Serve one table from order to bill.".into()),
            start_date: Some("2026-11-01".into()),
            target_date: Some("2026-11-20".into()),
        },
    )
    .expect("milestone");
    ws.create_milestone(
        &me,
        NewMilestone {
            project: "DEMO".into(),
            name: "Polish: sound".into(),
            goal: None,
            start_date: None,
            target_date: None,
        },
    )
    .expect("milestone");
    ws.create_custom_field(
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
            required_for_ready: None,
            show_on_card: Some(true),
        },
    )
    .expect("field");
    let mut queue = ticket("Order queue: tables by patience");
    queue.description = Some("Orders arrive in a queue.\n\nEach table loses patience.".into());
    queue.priority = Some(waypoint_api::Priority::High);
    queue.milestone = Some("First cut".into());
    queue.acceptance_criteria = Some(vec![
        "Orders show in arrival order".into(),
        "An impatient table moves up".into(),
    ]);
    queue.subtasks = Some(vec!["Queue model".into()]);
    // Only a person who administers creates a label: the agent names the one Sam made.
    ws.create_label(
        &me,
        NewLabel {
            project: Some("DEMO".into()),
            name: "gameplay".into(),
            color: None,
        },
    )
    .expect("label");
    queue.labels = Some(vec!["gameplay".into()]);
    queue.custom_fields = Some([("effort".to_owned(), json!("M"))].into());
    let mut save = ticket("Save at the end of service");
    save.depends_on = Some(vec!["#1".into()]);
    save.milestone = Some("First cut".into());
    let dropped = ticket("Weather slows deliveries");
    let gone = ticket("Removed idea");
    ws.create_tickets(&agent, "DEMO", vec![queue, save, dropped, gone])
        .expect("tickets");
    ws.set_status(&me, "DEMO-1", "Ready", false, None).expect("ready");
    ws.claim_ticket(&agent, "DEMO-1").expect("claim");
    ws.add_comment(&agent, "DEMO-1", "Started with the queue model.")
        .expect("comment");
    ws.add_link(
        &agent,
        "DEMO-1",
        "https://git.example.com/demo/game/merge_requests/4",
        LinkKind::MergeRequest,
        Some("MR 4"),
    )
    .expect("link");
    let item = ws
        .get_ticket("DEMO-1")
        .expect("t")
        .checklist
        .into_iter()
        .find(|i| i.kind == ChecklistKind::Subtask)
        .expect("item");
    ws.update_checklist_item(&agent, "DEMO-1", &item.id, None, Some(true), None)
        .expect("check");
    ws.set_status(&me, "DEMO-3", "Cancelled", false, Some("Out of scope for now"))
        .expect("cancel");
    ws.delete_ticket(&me, "DEMO-4").expect("delete");
    ws.capture(
        &me,
        CaptureInput {
            title: "Night mode for the icon".into(),
            project: None,
            note: None,
        },
    )
    .expect("capture");
    ws.archive_project(&me, "OLD", true).expect("archive");
    ws
}

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn read_tree(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(next) = stack.pop() {
        for entry in std::fs::read_dir(&next).expect("read dir").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path
                    .strip_prefix(dir)
                    .expect("relative")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(
                    relative,
                    std::fs::read_to_string(&path).expect("read").replace("\r\n", "\n"),
                );
            }
        }
    }
    out
}

#[test]
fn the_export_matches_the_golden_files() {
    let ws = fixture();
    let mut files = render(&ws, &ExportOptions::default()).expect("render");
    // The configuration carries random ids: checked for shape, not compared.
    let config: serde_json::Value =
        serde_json::from_str(&files.remove("waypoint.config.json").expect("config")).expect("json");
    assert_eq!(config["schemaVersion"], json!(1));
    assert!(
        !files.contains_key("DEMO/tickets/DEMO-4.md"),
        "deleted tickets are not exported"
    );
    assert!(
        !files.keys().any(|k| k.starts_with("OLD/")),
        "archived projects only on request"
    );
    let golden = golden_dir();
    if std::env::var_os("WAYPOINT_UPDATE_GOLDEN").is_some() {
        let _ = std::fs::remove_dir_all(&golden);
        for (relative, content) in &files {
            let path = golden.join(relative);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
            std::fs::write(path, content).expect("write");
        }
        return;
    }
    let expected = read_tree(&golden);
    assert_eq!(files.keys().collect::<Vec<_>>(), expected.keys().collect::<Vec<_>>());
    for (relative, content) in &files {
        assert_eq!(content, &expected[relative], "{relative} differs from its golden file");
    }
}

#[test]
fn two_exports_are_identical_and_a_rerun_cleans_up() {
    let ws = fixture();
    let dir = tempfile::tempdir().expect("dir");
    let options = ExportOptions {
        include_archived: true,
        ..ExportOptions::default()
    };
    let first = export(&ws, dir.path(), &options).expect("export");
    let root = dir.path().join(waypoint_export::EXPORT_DIR);
    let before = read_tree(&root);
    assert!(before.contains_key("OLD/project.md"));
    let second = export(&ws, dir.path(), &options).expect("again");
    assert_eq!(first.files, second.files);
    assert_eq!(before, read_tree(&root));
    // A ticket deleted between two exports leaves the folder too.
    let me = ws.human_ctx().expect("human");
    ws.delete_ticket(&me, "DEMO-2").expect("delete");
    export(&ws, dir.path(), &options).expect("third");
    assert!(!read_tree(&root).contains_key("DEMO/tickets/DEMO-2.md"));
}

#[test]
fn the_export_of_one_project_leaves_the_others_in_place() {
    let ws = fixture();
    let dir = tempfile::tempdir().expect("dir");
    export(&ws, dir.path(), &ExportOptions::default()).expect("full");
    let root = dir.path().join(waypoint_export::EXPORT_DIR);
    let before = read_tree(&root);
    let me = ws.human_ctx().expect("human");
    ws.delete_ticket(&me, "DEMO-2").expect("delete");
    let only = ExportOptions {
        project: Some("DEMO".into()),
        ..ExportOptions::default()
    };
    export(&ws, dir.path(), &only).expect("one project");
    let after = read_tree(&root);
    assert!(
        !after.contains_key("DEMO/tickets/DEMO-2.md"),
        "its own folder is rewritten"
    );
    let others = |tree: &std::collections::BTreeMap<String, String>| -> Vec<String> {
        tree.keys()
            .filter(|k| !k.starts_with("DEMO/") && k.contains('/'))
            .cloned()
            .collect()
    };
    assert!(!others(&before).is_empty());
    assert_eq!(others(&before), others(&after), "the other projects and the inbox stay");
}

#[test]
fn refuses_a_folder_that_is_not_an_export() {
    let ws = fixture();
    let dir = tempfile::tempdir().expect("dir");
    let root = dir.path().join(waypoint_export::EXPORT_DIR);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(root.join("notes.txt"), "keep me").expect("write");
    assert!(export(&ws, dir.path(), &ExportOptions::default()).is_err());
    assert!(root.join("notes.txt").exists());
}

/// What a hostile collaborator could commit beside a versioned export: links that point outside it.
/// Nothing is written through them and the files they point to stay as they were.
#[cfg(unix)]
#[test]
fn never_writes_through_a_symbolic_link() {
    use std::os::unix::fs::symlink;
    let ws = fixture();
    let dir = tempfile::tempdir().expect("dir");
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&outside).expect("mkdir");
    std::fs::write(outside.join("precious.txt"), "keep me").expect("write");

    let repo = dir.path().join("repo");
    let root = repo.join(waypoint_export::EXPORT_DIR);
    std::fs::create_dir_all(root.join("DEMO/tickets")).expect("mkdir");
    std::fs::write(root.join("waypoint.config.json"), "{}").expect("write");
    symlink(outside.join("precious.txt"), root.join("DEMO/tickets/DEMO-1.md")).expect("file link");
    assert!(export(&ws, &repo, &ExportOptions::default()).is_err());

    std::fs::remove_file(root.join("DEMO/tickets/DEMO-1.md")).expect("unlink");
    std::fs::remove_dir(root.join("DEMO/tickets")).expect("rmdir");
    symlink(&outside, root.join("DEMO/tickets")).expect("folder link");
    assert!(export(&ws, &repo, &ExportOptions::default()).is_err());

    let linked = dir.path().join("linked");
    std::fs::create_dir_all(&linked).expect("mkdir");
    symlink(&outside, linked.join(waypoint_export::EXPORT_DIR)).expect("root link");
    assert!(export(&ws, &linked, &ExportOptions::default()).is_err());

    let left: Vec<_> = std::fs::read_dir(&outside).expect("read").collect();
    assert_eq!(left.len(), 1, "nothing written outside");
    assert_eq!(
        std::fs::read_to_string(outside.join("precious.txt")).expect("read"),
        "keep me"
    );
}

#[test]
fn exports_one_project_without_the_inbox() {
    let ws = fixture();
    let files = render(
        &ws,
        &ExportOptions {
            project: Some("DEMO".into()),
            include_archived: false,
        },
    )
    .expect("render");
    assert!(
        files
            .keys()
            .all(|k| k == "waypoint.config.json" || k.starts_with("DEMO/")),
        "{:?}",
        files.keys()
    );
}

/// What a YAML reader would take for another type is quoted: a date-shaped title, a field keyed `on`.
#[test]
fn the_front_matter_keeps_every_string_a_string() {
    let ws = fixture();
    let me = ws.human_ctx().expect("human");
    ws.create_custom_field(
        &me,
        NewCustomField {
            key: "on".into(),
            name: "On".into(),
            field_type: FieldType::Text,
            options: None,
            type_ids: None,
            required_for_ready: None,
            show_on_card: None,
        },
    )
    .expect("field");
    let mut dated = ticket("2026-12-01");
    dated.custom_fields = Some([("on".to_owned(), json!("<<"))].into());
    ws.create_tickets(&me, "DEMO", vec![dated]).expect("ticket");
    let files = render(&ws, &ExportOptions::default()).expect("render");
    let file = &files["DEMO/tickets/DEMO-5.md"];
    assert!(file.contains("\ntitle: \"2026-12-01\"\n"), "{file}");
    assert!(file.contains("\n  \"on\": \"<<\"\n"), "{file}");
    assert!(file.contains("\ncreated_at: 2026-"), "{file}");
}
