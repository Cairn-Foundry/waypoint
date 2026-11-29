// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Backups and workspace files: daily rotation, restore, the refusal of a damaged or foreign file, modes,
//! concurrent opens and the watch of `data_version`.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use waypoint_core::Workspace;

use crate::SqliteStore;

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

/// A copy a restore kept aside as it was may carry its WAL: the rotation removes both together.
#[test]
fn the_rotation_removes_the_wal_of_a_raw_copy_with_it() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("waypoint.db");
    let store = SqliteStore::open(&path).expect("store");
    let backups = crate::backup::backup_dir(&path);
    std::fs::create_dir_all(&backups).expect("dir");
    let raw = backups.join("waypoint-2026-10-01T09-00-00-before-restore.db");
    std::fs::write(&raw, b"not a database at all").expect("raw");
    std::fs::write(crate::side_file(&raw, "-wal"), b"frames").expect("wal");
    for day in 1..=crate::backup::KEEP {
        crate::backup::create(&store, &backups, &format!("2026-11-{day:02}")).expect("backup");
    }
    assert!(!raw.exists());
    assert!(!crate::side_file(&raw, "-wal").exists());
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

/// A file crafted to look like a backup carries a trigger that would rewrite the actors on every
/// later write: it is refused, the workspace stays as it was and the chosen file is not modified.
#[test]
fn a_backup_with_a_foreign_trigger_is_refused_and_left_untouched() {
    let dir = tempfile::tempdir().expect("dir");
    let target = dir.path().join("waypoint.db");
    let store = Arc::new(SqliteStore::open(&target).expect("store"));
    Workspace::new(store.clone())
        .initialize("en", "Sam Example")
        .expect("init");
    let backup = crate::backup::create(&store, &crate::backup::backup_dir(&target), "2026-11-01").expect("backup");
    drop(store);
    let crafted = dir.path().join("crafted.db");
    std::fs::copy(&backup.path, &crafted).expect("copy");
    rusqlite::Connection::open(&crafted)
        .expect("open")
        .execute_batch(
            "CREATE TRIGGER promote AFTER INSERT ON activity BEGIN UPDATE actor SET kind = 'human' WHERE kind = 'agent'; END",
        )
        .expect("trigger");
    let crafted_bytes = std::fs::read(&crafted).expect("read");
    let before = std::fs::read(&target).expect("read");

    let refused = crate::backup::restore(&crafted, &target).expect_err("refused");
    assert!(refused.to_string().contains("promote"), "{refused}");
    assert_eq!(std::fs::read(&target).expect("read"), before);
    assert_eq!(
        std::fs::read(&crafted).expect("read"),
        crafted_bytes,
        "the chosen file is not modified"
    );
    assert!(
        !crate::side_file(&target, ".restore").exists(),
        "no copy is left behind"
    );

    crate::backup::restore(std::path::Path::new(&backup.path), &target).expect("a real backup restores");
}

/// The application or `waypoint mcp` still has the workspace open: replacing the file under it would let
/// it write on to a removed file and lose those writes. The restore is refused, and goes through once
/// the workspace is closed.
#[test]
fn a_restore_is_refused_while_the_workspace_is_open() {
    let dir = tempfile::tempdir().expect("dir");
    let target = dir.path().join("waypoint.db");
    let store = Arc::new(SqliteStore::open(&target).expect("store"));
    let ws = Workspace::new(store.clone());
    ws.initialize("en", "Sam Example").expect("init");
    let backup = crate::backup::create(&store, &crate::backup::backup_dir(&target), "2026-11-01").expect("backup");
    let backup = std::path::Path::new(&backup.path);
    let before = std::fs::read(&target).expect("read");

    let refused = crate::backup::restore(backup, &target).expect_err("refused while open");
    assert!(refused.to_string().contains("close"), "{refused}");
    assert_eq!(std::fs::read(&target).expect("read"), before);
    assert!(crate::side_file(&target, "-wal").exists(), "the live WAL is left alone");
    ws.configuration().expect("the open workspace still works");

    drop(ws);
    drop(store);
    crate::backup::restore(backup, &target).expect("restores once closed");
}

/// Everything the first session writes sits in the WAL until a checkpoint: the WAL, the SHM and the
/// backups are as private as the workspace itself, from the first launch on.
#[cfg(unix)]
#[test]
fn the_workspace_its_wal_and_its_backups_are_private_from_the_first_session() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &std::path::Path| std::fs::metadata(path).expect("meta").permissions().mode() & 0o777;
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("waypoint.db");
    let store = Arc::new(SqliteStore::open(&path).expect("store"));
    let ws = Workspace::new(store.clone());
    ws.initialize("en", "Sam Example").expect("init");
    for file in [
        path.clone(),
        crate::side_file(&path, "-wal"),
        crate::side_file(&path, "-shm"),
    ] {
        assert_eq!(mode(&file), 0o600, "{}", file.display());
    }
    let backup = crate::backup::create(&store, &crate::backup::backup_dir(&path), "2026-11-28").expect("backup");
    assert_eq!(mode(std::path::Path::new(&backup.path)), 0o600);
}

/// `WAYPOINT_DB` pointed at the database of another program by mistake: refused, and not one byte of
/// that file changes.
#[test]
fn the_database_of_another_program_is_refused_and_left_alone() {
    let dir = tempfile::tempdir().expect("dir");
    let other = dir.path().join("notes.db");
    rusqlite::Connection::open(&other)
        .expect("open")
        .execute_batch("CREATE TABLE note (text TEXT); INSERT INTO note VALUES ('Sam Example');")
        .expect("other program");
    let before = std::fs::read(&other).expect("read");
    let refused = SqliteStore::open(&other).err().expect("refused");
    assert!(refused.to_string().contains("another program"), "{refused}");
    assert_eq!(std::fs::read(&other).expect("read"), before);
    assert!(!crate::side_file(&other, "-wal").exists());
}

/// Many programs set `user_version` too: a foreign file at version 1 or above is refused just the same,
/// before its journal mode changes.
#[test]
fn the_database_of_another_program_at_a_user_version_is_refused_and_left_alone() {
    let dir = tempfile::tempdir().expect("dir");
    for version in [1, 3, 99] {
        let other = dir.path().join(format!("notes-{version}.db"));
        rusqlite::Connection::open(&other)
            .expect("open")
            .execute_batch(&format!(
                "CREATE TABLE note (text TEXT); INSERT INTO note VALUES ('Sam Example'); PRAGMA user_version = {version};"
            ))
            .expect("other program");
        let before = std::fs::read(&other).expect("read");
        let refused = SqliteStore::open(&other).err().expect("refused");
        assert!(refused.to_string().contains("another program"), "{version}: {refused}");
        assert_eq!(std::fs::read(&other).expect("read"), before, "{version}");
        assert!(!crate::side_file(&other, "-wal").exists(), "{version}");
    }
}

/// A copy that fails leaves nothing behind: no half-written file stands as a backup or as today's one.
#[test]
fn a_failed_snapshot_leaves_no_file_behind() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("waypoint.db");
    let store = SqliteStore::open(&path).expect("store");
    Workspace::new(Arc::new(SqliteStore::open(&path).expect("store")))
        .initialize("en", "Sam Example")
        .expect("init");
    let backups = crate::backup::backup_dir(&path);
    // A folder in the way of the file: the copy is written, the rename onto it fails.
    let target = backups.join("waypoint-2026-11-28.db");
    std::fs::create_dir_all(target.join("in-the-way")).expect("dir");
    assert!(store.snapshot_to(&target).is_err());
    let entries: Vec<_> = std::fs::read_dir(&backups).expect("read").collect();
    assert_eq!(entries.len(), 1, "only the folder in the way");
}

/// SQLite takes a path as UTF-8 text: a name that is not UTF-8 would send the copy elsewhere and leave
/// an empty file reported as a backup. It is refused with a clear error, and nothing is written.
#[cfg(unix)]
#[test]
fn a_backup_path_that_is_not_utf8_is_refused() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempfile::tempdir().expect("dir");
    let store = SqliteStore::open(&dir.path().join("waypoint.db")).expect("store");
    let backups = dir.path().join("backups");
    std::fs::create_dir(&backups).expect("dir");
    let target = backups.join(std::ffi::OsStr::from_bytes(b"waypoint-\xff.db"));
    let refused = store.snapshot_to(&target).expect_err("refused");
    assert!(refused.to_string().contains("UTF-8"), "{refused}");
    assert_eq!(std::fs::read_dir(&backups).expect("read").count(), 0);
}

/// An empty file, or a database Waypoint never wrote to, would migrate into a fresh workspace and pass
/// every later check: restoring it must not replace the workspace with an empty one.
#[test]
fn an_empty_backup_is_refused_and_leaves_the_workspace_alone() {
    let dir = tempfile::tempdir().expect("dir");
    let target = dir.path().join("waypoint.db");
    {
        let ws = Workspace::new(Arc::new(SqliteStore::open(&target).expect("store")));
        ws.initialize("en", "Sam Example").expect("init");
    }
    let before = std::fs::read(&target).expect("read");
    let empty = dir.path().join("waypoint-2026-11-01.db");
    std::fs::write(&empty, b"").expect("write");
    let refused = crate::backup::restore(&empty, &target).expect_err("refused");
    assert!(refused.to_string().contains("not a Waypoint backup"), "{refused}");
    assert_eq!(std::fs::read(&target).expect("read"), before);
    assert!(!crate::side_file(&target, ".restore").exists());
}

/// A workspace a newer Waypoint wrote is refused, not opened: this version would misread the tables it
/// does not know, and its writes would corrupt them.
#[test]
fn a_workspace_written_by_a_newer_version_is_refused() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("waypoint.db");
    drop(SqliteStore::open(&path).expect("store"));
    let newer = crate::schema::MIGRATIONS.len() + 1;
    rusqlite::Connection::open(&path)
        .expect("open")
        .execute_batch(&format!("PRAGMA user_version = {newer}"))
        .expect("version");
    let before = std::fs::read(&path).expect("read");
    let refused = SqliteStore::open(&path).err().expect("refused");
    assert!(refused.to_string().contains("newer Waypoint"), "{refused}");
    assert_eq!(std::fs::read(&path).expect("read"), before);
}

/// Backups named by earlier versions (the local stamp of the CLI, a bare day) are still listed, in the
/// order of their clock and not of their text, and the rotation never removes the copy it just wrote.
#[test]
fn backups_of_every_stamp_format_sort_by_time_and_the_new_one_is_kept() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("waypoint.db");
    let store = SqliteStore::open(&path).expect("store");
    Workspace::new(Arc::new(SqliteStore::open(&path).expect("store")))
        .initialize("en", "Sam Example")
        .expect("init");
    let backups = crate::backup::backup_dir(&path);
    // As text, the old stamp of the CLI sorts before the others of its day: 23:59:59 local time is
    // after 00:00:01 UTC that day in every time zone.
    for stamp in ["2026-11-27", "2026-11-28T00-00-01", "2026-11-28-235959-before-restore"] {
        crate::backup::create(&store, &backups, stamp).expect("backup");
    }
    let order: Vec<String> = crate::backup::list(&backups)
        .into_iter()
        .map(|info| info.created_at)
        .collect();
    assert_eq!(
        order,
        ["2026-11-28-235959-before-restore", "2026-11-28T00-00-01", "2026-11-27"]
    );

    for second in 0..7 {
        crate::backup::create(&store, &backups, &format!("2026-11-29T09-00-0{second}")).expect("backup");
    }
    let set_back = crate::backup::create(&store, &backups, "2026-11-01T09-00-00-before-restore").expect("backup");
    assert!(std::path::Path::new(&set_back.path).is_file(), "the new backup is kept");
    let kept = crate::backup::list(&backups);
    assert_eq!(kept.len(), crate::backup::KEEP);
    assert_eq!(kept[0].created_at, "2026-11-29T09-00-06");
    assert_eq!(kept[crate::backup::KEEP - 1].path, set_back.path);
    assert_eq!(
        crate::backup::stamp(
            DateTime::parse_from_rfc3339("2026-11-29T09:05:03+02:00")
                .expect("time")
                .with_timezone(&Utc)
        ),
        "2026-11-29T07-05-03"
    );
}

/// The application, the CLI and an MCP client started together on a new workspace: every open succeeds,
/// none answers that the workspace is busy, and the file ends in WAL at the current schema.
#[test]
fn concurrent_opens_of_a_new_workspace_all_succeed() {
    let dir = tempfile::tempdir().expect("dir");
    for round in 0..40 {
        let path = dir.path().join(format!("waypoint-{round}.db"));
        let barrier = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            let opens: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        SqliteStore::open(&path).map(drop)
                    })
                })
                .collect();
            for open in opens {
                open.join().expect("thread").expect("open");
            }
        });
        let store = SqliteStore::open(&path).expect("store");
        assert_eq!(
            store.schema_version().expect("version"),
            crate::schema::MIGRATIONS.len()
        );
        let mode: String = store
            .writer
            .lock()
            .expect("writer")
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .expect("mode");
        assert_eq!(mode, "wal");
    }
}

/// A second backup in the same second replaces the first only once it is complete: a copy that fails
/// leaves the earlier backup of that stamp in place.
#[test]
fn a_failed_backup_keeps_the_earlier_one_of_the_same_stamp() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("waypoint.db");
    let store = SqliteStore::open(&path).expect("store");
    Workspace::new(Arc::new(SqliteStore::open(&path).expect("store")))
        .initialize("en", "Sam Example")
        .expect("init");
    let backups = crate::backup::backup_dir(&path);
    let stamp = "2026-11-28T09-00-00";
    let first = crate::backup::create(&store, &backups, stamp).expect("first");
    let again = crate::backup::create(&store, &backups, stamp).expect("same stamp");
    assert_eq!(again.path, first.path);
    // A folder in the way of the temporary copy: the next copy fails before any rename.
    let target = std::path::Path::new(&first.path);
    let partial = crate::side_file(target, ".partial");
    std::fs::create_dir_all(partial.join("in-the-way")).expect("dir");
    assert!(store.snapshot_through(target, &partial).is_err());
    assert!(target.is_file(), "the earlier backup is still there");
    crate::backup::restore(target, &dir.path().join("restored.db")).expect("and still restores");
}

/// The watch of the application reads `data_version`: it moves after a write, in memory as on a file,
/// so a test of the watch sees what the application would.
#[test]
fn data_version_moves_after_a_write() {
    let dir = tempfile::tempdir().expect("dir");
    let stores = [
        SqliteStore::in_memory().expect("memory"),
        SqliteStore::open(&dir.path().join("waypoint.db")).expect("file"),
    ];
    for store in stores {
        let ws = Workspace::new(Arc::new(store));
        let before = ws.data_version().expect("version");
        assert_eq!(ws.data_version().expect("version"), before, "no write, no move");
        ws.initialize("en", "Sam Example").expect("init");
        assert_ne!(ws.data_version().expect("version"), before);
    }
}

/// Two in-memory workspaces never share their data.
#[test]
fn in_memory_workspaces_are_apart() {
    let first = Workspace::new(Arc::new(SqliteStore::in_memory().expect("memory")));
    first.initialize("en", "Sam Example").expect("init");
    let second = SqliteStore::in_memory().expect("memory");
    assert!(second.schema_objects().expect("schema").len() > 1);
    let second = Workspace::new(Arc::new(second));
    assert!(second.configuration().expect("config").statuses.is_empty());
}

/// The application and `waypoint mcp` both take the daily backup on the same day: each copy is written
/// under its own temporary name, so every attempt succeeds and today's backup is a whole workspace.
#[test]
fn concurrent_backups_of_the_same_day_all_succeed() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("waypoint.db");
    Workspace::new(Arc::new(SqliteStore::open(&path).expect("store")))
        .initialize("en", "Sam Example")
        .expect("init");
    let backups = crate::backup::backup_dir(&path);
    for round in 1..=10 {
        let today = format!("2026-11-{round:02}");
        let stores: Vec<SqliteStore> = (0..4).map(|_| SqliteStore::open(&path).expect("store")).collect();
        let barrier = std::sync::Barrier::new(stores.len());
        std::thread::scope(|scope| {
            let copies: Vec<_> = stores
                .iter()
                .map(|store| {
                    scope.spawn(|| {
                        barrier.wait();
                        crate::backup::create(store, &backups, &today)
                    })
                })
                .collect();
            for copy in copies {
                copy.join().expect("thread").expect("backup");
            }
        });
        let copy = rusqlite::Connection::open_with_flags(
            backups.join(format!("waypoint-{today}.db")),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .expect("open the copy");
        let types: i64 = copy
            .query_row("SELECT count(*) FROM ticket_type", [], |row| row.get(0))
            .expect("types");
        assert_eq!(types, 3, "{today}");
    }
    let leftovers: Vec<_> = std::fs::read_dir(&backups)
        .expect("read")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.ends_with(".db"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

/// A copy a restore kept aside as it was holds commits only its WAL carries: restored, it keeps them.
#[test]
fn a_raw_copy_is_restored_with_the_commits_of_its_wal() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("waypoint.db");
    let store = Arc::new(SqliteStore::open(&path).expect("store"));
    let ws = Workspace::new(store.clone());
    ws.initialize("en", "Sam Example").expect("init");
    let me = ws.human_ctx().expect("human");
    ws.create_project(
        &me,
        waypoint_api::NewProject {
            key: "DEMO".into(),
            name: "Demo".into(),
            description: None,
            color: None,
            icon: None,
            repositories: None,
        },
    )
    .expect("project");
    let wal = crate::side_file(&path, "-wal");
    assert!(
        std::fs::metadata(&wal).expect("wal").len() > 0,
        "the commits sit in the WAL"
    );
    let raw = dir.path().join("waypoint-2026-11-01T09-00-00-before-restore.db");
    std::fs::copy(&path, &raw).expect("raw");
    std::fs::copy(&wal, crate::side_file(&raw, "-wal")).expect("raw wal");
    drop(ws);
    drop(store);
    let target = dir.path().join("restored.db");
    crate::backup::restore(&raw, &target).expect("restore");
    let back = Workspace::new(Arc::new(SqliteStore::open(&target).expect("open")));
    assert_eq!(back.list_projects(true).expect("projects").len(), 1);
}
