// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Backups: a daily `VACUUM INTO` copy next to the workspace, the seven most recent kept.

use std::path::{Path, PathBuf};

use waypoint_api::BackupInfo;
use waypoint_core::{Error, Result};

use crate::SqliteStore;

pub const KEEP: usize = 7;
const PREFIX: &str = "waypoint-";

/// The backup folder of a workspace file: `backups/` beside it.
pub fn backup_dir(database: &Path) -> PathBuf {
    database
        .parent()
        .map_or_else(|| PathBuf::from("backups"), |dir| dir.join("backups"))
}

/// The backups in `dir`, newest first.
pub fn list(dir: &Path) -> Vec<BackupInfo> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<BackupInfo> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let stamp = name.strip_prefix(PREFIX)?.strip_suffix(".db")?.to_owned();
            let meta = entry.metadata().ok()?;
            Some(BackupInfo {
                path: entry.path().to_string_lossy().into_owned(),
                created_at: stamp,
                size_bytes: meta.len(),
            })
        })
        .collect();
    found.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    found
}

/// Writes a backup now, then keeps only the [`KEEP`] most recent ones.
pub fn create(store: &SqliteStore, dir: &Path, stamp: &str) -> Result<BackupInfo> {
    std::fs::create_dir_all(dir).map_err(|e| Error::Storage(format!("cannot create {}: {e}", dir.display())))?;
    let target = dir.join(format!("{PREFIX}{stamp}.db"));
    if target.exists() {
        std::fs::remove_file(&target).map_err(|e| Error::Storage(e.to_string()))?;
    }
    store.snapshot_to(&target)?;
    for old in list(dir).into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(old.path);
    }
    let size_bytes = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
    Ok(BackupInfo {
        path: target.to_string_lossy().into_owned(),
        created_at: stamp.to_owned(),
        size_bytes,
    })
}

/// Writes today's backup unless one exists already. `today` is `YYYY-MM-DD`.
pub fn daily(store: &SqliteStore, dir: &Path, today: &str) -> Result<Option<BackupInfo>> {
    if list(dir).iter().any(|backup| backup.created_at.starts_with(today)) {
        return Ok(None);
    }
    create(store, dir, today).map(Some)
}

/// Replaces the workspace file with a backup. The caller makes sure nothing has the workspace open.
pub fn restore(backup: &Path, database: &Path) -> Result<()> {
    if !backup.is_file() {
        return Err(Error::not_found(format!("backup {}", backup.display())));
    }
    // The candidate must open and be healthy before it replaces anything.
    let candidate = SqliteStore::open(backup)?;
    let problems = candidate.integrity_check()?;
    drop(candidate);
    if !problems.is_empty() {
        return Err(Error::Conflict(format!(
            "the backup is damaged: {}",
            problems.join("; ")
        )));
    }
    for suffix in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{suffix}", database.display()));
        if side.exists() {
            std::fs::remove_file(&side).map_err(|e| Error::Storage(e.to_string()))?;
        }
    }
    std::fs::copy(backup, database).map_err(|e| Error::Storage(format!("cannot restore: {e}")))?;
    Ok(())
}
