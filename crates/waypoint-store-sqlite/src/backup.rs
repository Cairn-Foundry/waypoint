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
    // A backup of the same stamp is replaced by the rename of the finished copy, never removed first: a
    // copy that fails then leaves the earlier one in place.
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

/// A backup checked and ready to replace a workspace: a private copy beside it, migrated, healthy, and
/// holding no table, view or trigger this version does not write. The file the person chose is never
/// modified. Dropped without [`Candidate::replace`], the copy is removed.
pub struct Candidate {
    path: PathBuf,
}

/// Prepares `backup` to replace `database`, refusing it before anything else is touched.
pub fn candidate(backup: &Path, database: &Path) -> Result<Candidate> {
    if !backup.is_file() {
        return Err(Error::not_found(format!("backup {}", backup.display())));
    }
    let candidate = Candidate {
        path: crate::side_file(database, ".restore"),
    };
    candidate.discard();
    if let Some(dir) = database.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::Storage(format!("cannot create {}: {e}", dir.display())))?;
    }
    std::fs::copy(backup, &candidate.path).map_err(|e| Error::Storage(format!("cannot read the backup: {e}")))?;
    // An empty file, or one Waypoint never migrated, would open as a fresh workspace and pass every check
    // below: restoring it would replace the workspace with an empty one.
    if written_version(&candidate.path)? == 0 {
        return Err(Error::Conflict(
            "this file is not a Waypoint backup: it holds no workspace".into(),
        ));
    }
    let store = SqliteStore::open(&candidate.path)?;
    let problems = store.integrity_check()?;
    if !problems.is_empty() {
        return Err(Error::Conflict(format!(
            "the backup is damaged: {}",
            problems.join("; ")
        )));
    }
    // A trigger or a view hidden in a file would run on every later write of the workspace.
    let expected = SqliteStore::in_memory()?.schema_objects()?;
    let found = store.schema_objects()?;
    if found != expected {
        let foreign: Vec<&str> = found.difference(&expected).map(|(_, name, _)| name.as_str()).collect();
        return Err(Error::Conflict(format!(
            "this file is not a Waypoint backup of this version: unexpected schema ({})",
            if foreign.is_empty() {
                "objects missing".to_owned()
            } else {
                foreign.join(", ")
            }
        )));
    }
    drop(store);
    Ok(candidate)
}

/// The `user_version` of a file, read without creating or migrating anything: 0 for an empty file.
fn written_version(path: &Path) -> Result<usize> {
    let connection = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(crate::storage)?;
    connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(crate::storage)
}

impl Candidate {
    fn discard(&self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(crate::side_file(&self.path, suffix));
        }
    }

    /// Puts the checked copy in place of `database`. The caller makes sure nothing has it open.
    pub fn replace(self, database: &Path) -> Result<()> {
        for suffix in ["-wal", "-shm"] {
            let side = crate::side_file(database, suffix);
            if side.exists() {
                std::fs::remove_file(&side).map_err(|e| Error::Storage(e.to_string()))?;
            }
        }
        std::fs::rename(&self.path, database).map_err(|e| Error::Storage(format!("cannot restore: {e}")))
    }
}

impl Drop for Candidate {
    fn drop(&mut self) {
        self.discard();
    }
}

/// Replaces the workspace file with a backup. The caller makes sure nothing has the workspace open.
pub fn restore(backup: &Path, database: &Path) -> Result<()> {
    candidate(backup, database)?.replace(database)
}
