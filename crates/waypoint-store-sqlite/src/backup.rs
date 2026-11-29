// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Backups: a daily `VACUUM INTO` copy next to the workspace, the seven most recent kept.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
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

/// The stamp of a backup taken at `now`. Every entry point names its backups with it, in UTC, so the
/// files of the CLI, the application and the server sort by the same clock.
pub fn stamp(now: DateTime<Utc>) -> String {
    now.format(STAMP).to_string()
}

/// The day of a daily backup taken at `now`, in UTC like [`stamp`].
pub fn day(now: DateTime<Utc>) -> String {
    now.format(DAY).to_string()
}

const STAMP: &str = "%Y-%m-%dT%H-%M-%S";
const DAY: &str = "%Y-%m-%d";
/// The stamp the CLI wrote before [`stamp`], in local time.
const OLD_CLI_STAMP: &str = "%Y-%m-%d-%H%M%S";

/// When the backup of `stamp` was taken, from the stamp alone: what follows the time, such as
/// `-before-restore`, is a label. A bare day counts from its start, in UTC.
fn taken_at(stamp: &str) -> Option<DateTime<Utc>> {
    if let Ok((time, _)) = NaiveDateTime::parse_and_remainder(stamp, STAMP) {
        return Some(time.and_utc());
    }
    if let Ok((time, _)) = NaiveDateTime::parse_and_remainder(stamp, OLD_CLI_STAMP) {
        return Local
            .from_local_datetime(&time)
            .earliest()
            .map(|local| local.with_timezone(&Utc));
    }
    let (date, _) = NaiveDate::parse_and_remainder(stamp, DAY).ok()?;
    Some(date.and_time(NaiveTime::MIN).and_utc())
}

/// The backups in `dir`, newest first. The order is the time each stamp names, not the text of the
/// names: two stamp formats of the same day would sort apart from their clock. A name that holds no time
/// counts from the last change of its file.
pub fn list(dir: &Path) -> Vec<BackupInfo> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(DateTime<Utc>, DateTime<Utc>, BackupInfo)> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let stamp = name.strip_prefix(PREFIX)?.strip_suffix(".db")?.to_owned();
            let meta = entry.metadata().ok()?;
            let modified = meta.modified().map_or(DateTime::UNIX_EPOCH, DateTime::<Utc>::from);
            let taken = taken_at(&stamp).unwrap_or(modified);
            Some((
                taken,
                modified,
                BackupInfo {
                    path: entry.path().to_string_lossy().into_owned(),
                    created_at: stamp,
                    size_bytes: meta.len(),
                },
            ))
        })
        .collect();
    found.sort_by(|a, b| (b.0, b.1, &b.2.created_at).cmp(&(a.0, a.1, &a.2.created_at)));
    found.into_iter().map(|(_, _, info)| info).collect()
}

/// Writes a backup now, then keeps only the [`KEEP`] most recent ones.
pub fn create(store: &SqliteStore, dir: &Path, stamp: &str) -> Result<BackupInfo> {
    std::fs::create_dir_all(dir).map_err(|e| Error::Storage(format!("cannot create {}: {e}", dir.display())))?;
    let target = dir.join(format!("{PREFIX}{stamp}.db"));
    // A backup of the same stamp is replaced by the rename of the finished copy, never removed first: a
    // copy that fails then leaves the earlier one in place.
    store.snapshot_to(&target)?;
    // The copy just written is kept whatever its stamp says: a clock set back, or a stamp that sorts
    // before the others, must not remove it before the caller hands out its path.
    let others = list(dir).into_iter().filter(|old| Path::new(&old.path) != target);
    for old in others.skip(KEEP - 1) {
        // A copy kept aside as it was by a restore may carry its WAL beside it.
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(crate::side_file(Path::new(&old.path), suffix));
        }
    }
    let size_bytes = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
    Ok(BackupInfo {
        path: target.to_string_lossy().into_owned(),
        created_at: stamp.to_owned(),
        size_bytes,
    })
}

/// Writes today's backup unless one exists already. `today` comes from [`day`].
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
    // A copy a restore kept aside as it was carries its WAL: the checks below read those commits in.
    let wal = crate::side_file(backup, "-wal");
    if wal.is_file() {
        std::fs::copy(&wal, crate::side_file(&candidate.path, "-wal"))
            .map_err(|e| Error::Storage(format!("cannot read the WAL of the backup: {e}")))?;
    }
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

/// Refuses while another connection, of this process or another, has `database` open. The file is about
/// to be replaced and its WAL removed: the application or `waypoint mcp` would go on writing to a file
/// nobody reads again. Every WAL connection holds a shared lock on the file for as long as it is open, so
/// an exclusive lock taken without waiting tells. A file that is not a readable database cannot be open
/// as a workspace, and is left to the restore it needs.
pub fn ensure_closed(database: &Path) -> Result<()> {
    hold_closed(database).map(drop)
}

/// [`ensure_closed`], keeping the exclusive lock for as long as the connection it answers lives.
fn hold_closed(database: &Path) -> Result<Option<rusqlite::Connection>> {
    if !database.exists() {
        return Ok(None);
    }
    let connection = rusqlite::Connection::open_with_flags(database, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(crate::storage)?;
    // Closed after the swap, this connection would remove by name the WAL of the restored file: it keeps
    // its own instead, which by then is a file nobody can reach.
    let mut persist: std::ffi::c_int = 1;
    // SAFETY: the handle is a live connection, and the persist-WAL control reads and writes one int.
    unsafe {
        rusqlite::ffi::sqlite3_file_control(
            connection.handle(),
            c"main".as_ptr(),
            rusqlite::ffi::SQLITE_FCNTL_PERSIST_WAL,
            (&raw mut persist).cast(),
        );
    }
    match connection.execute_batch("PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE; COMMIT;") {
        Err(error) if crate::is_busy(&error) => Err(Error::Conflict(
            "the workspace is open in another program: close the application and every MCP client, then restore again"
                .into(),
        )),
        Err(_) => Ok(None),
        Ok(()) => Ok(Some(connection)),
    }
}

impl Candidate {
    fn discard(&self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(crate::side_file(&self.path, suffix));
        }
    }

    /// Puts the checked copy in place of `database`, unless another connection still has it open.
    pub fn replace(self, database: &Path) -> Result<()> {
        // Held until the copy is in place: a program opening the workspace in between would go on writing to
        // the file about to be replaced. Windows removes no open file, so there the lock goes first and a
        // program that opens meanwhile makes the swap fail instead.
        let lock = hold_closed(database)?;
        #[cfg(windows)]
        drop(lock);
        for suffix in ["-wal", "-shm"] {
            let side = crate::side_file(database, suffix);
            if side.exists() {
                std::fs::remove_file(&side).map_err(|e| Error::Storage(e.to_string()))?;
            }
        }
        let swapped =
            std::fs::rename(&self.path, database).map_err(|e| Error::Storage(format!("cannot restore: {e}")));
        #[cfg(not(windows))]
        drop(lock);
        swapped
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
