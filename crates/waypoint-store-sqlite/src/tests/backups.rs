// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Backups: daily rotation, restore, and the refusal of a damaged file.

use std::sync::Arc;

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
