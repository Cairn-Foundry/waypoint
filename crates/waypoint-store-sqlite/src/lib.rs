// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The SQLite implementation of the core's `Store`: one file per workspace, WAL, shared by the
//! application, the MCP server and the CLI.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use waypoint_core::{Error, Result, Store, Tx};

pub mod account;
pub mod backup;
pub mod paths;
pub mod profiles;
mod schema;
mod tx;

use tx::SqliteTx;

const READERS: usize = 4;

pub(crate) fn storage(error: rusqlite::Error) -> Error {
    match &error {
        rusqlite::Error::SqliteFailure(code, _) if code.code == rusqlite::ErrorCode::DatabaseBusy => {
            Error::Conflict("the workspace is busy, try again".into())
        }
        rusqlite::Error::SqliteFailure(code, _) if code.code == rusqlite::ErrorCode::ConstraintViolation => {
            Error::Conflict(format!("constraint violated: {error}"))
        }
        _ => Error::Storage(error.to_string()),
    }
}

pub struct SqliteStore {
    writer: Mutex<Connection>,
    readers: Vec<Mutex<Connection>>,
    next_reader: AtomicUsize,
    /// A connection that never writes, so its `data_version` moves on every commit of another connection.
    watcher: Mutex<Connection>,
    path: Option<PathBuf>,
}

fn configure(connection: &Connection) -> Result<()> {
    connection.busy_timeout(Duration::from_secs(5)).map_err(storage)?;
    connection
        .execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL; PRAGMA temp_store = MEMORY;")
        .map_err(storage)
}

/// Waypoint sets `user_version` in the transaction that creates its first table, so a file at version 0
/// that already holds tables belongs to another program: `WAYPOINT_DB` pointed at it by mistake must not
/// migrate it into a workspace. Other programs set `user_version` too, so a file at a later version must
/// also hold the tables every Waypoint schema starts with. Only reads, so the file is left as it was.
fn refuse_foreign(connection: &Connection, path: &Path) -> Result<()> {
    let (version, objects, workspace_tables): (i64, i64, i64) = connection
        .query_row(
            "SELECT (SELECT user_version FROM pragma_user_version), (SELECT count(*) FROM sqlite_master),
                    (SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN ('setting', 'ticket'))",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(storage)?;
    let is_foreign = if version == 0 {
        objects > 0
    } else {
        workspace_tables < 2
    };
    if is_foreign {
        return Err(Error::Conflict(format!(
            "{} is a database of another program, not a Waypoint workspace",
            path.display()
        )));
    }
    Ok(())
}

/// Switches the file to WAL. The switch needs the file to itself and SQLite does not always wait through
/// the busy handler for it, so it is retried for a moment while another process opens the same new file;
/// a file that process already switched is accepted as it is.
fn use_wal(connection: &Connection) -> Result<()> {
    const ATTEMPTS: u32 = 100;
    let journal_mode = |sql: &str| connection.query_row(sql, [], |row| row.get::<_, String>(0));
    let mut attempt = 0;
    loop {
        match journal_mode("PRAGMA journal_mode = WAL") {
            Ok(_) => return Ok(()),
            Err(error) if is_busy(&error) => {
                if journal_mode("PRAGMA journal_mode").is_ok_and(|mode| mode.eq_ignore_ascii_case("wal")) {
                    return Ok(());
                }
                attempt += 1;
                if attempt == ATTEMPTS {
                    return Err(storage(error));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => return Err(storage(error)),
        }
    }
}

fn is_busy(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::SqliteFailure(code, _) if code.code == rusqlite::ErrorCode::DatabaseBusy)
}

fn migrate(connection: &mut Connection) -> Result<()> {
    // The write lock serializes two processes that open a new file at the same time.
    let tx = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage)?;
    let version: usize = tx
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(storage)?;
    if version > schema::MIGRATIONS.len() {
        return Err(Error::Conflict(format!(
            "this workspace was written by a newer Waypoint (schema {version}); update the application"
        )));
    }
    for (index, migration) in schema::MIGRATIONS.iter().enumerate().skip(version) {
        tx.execute_batch(migration).map_err(storage)?;
        tx.execute_batch(&format!("PRAGMA user_version = {}", index + 1))
            .map_err(storage)?;
    }
    tx.commit().map_err(storage)
}

impl SqliteStore {
    /// Opens (and creates or migrates) the workspace file at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| Error::Storage(format!("cannot create {}: {e}", parent.display())))?;
        }
        // SQLite gives the WAL and SHM files the mode of the database: a file private from its first
        // byte keeps every page written later private too, the first session included.
        create_private(path)?;
        let mut writer = Connection::open(path).map_err(storage)?;
        // The busy timeout comes first: another process opening the same file at this moment holds its
        // locks for a few milliseconds, and the reads below must wait for them, not fail.
        configure(&writer)?;
        refuse_foreign(&writer, path)?;
        use_wal(&writer)?;
        migrate(&mut writer)?;
        for file in [path.to_owned(), side_file(path, "-wal"), side_file(path, "-shm")] {
            if file.exists() {
                restrict_permissions(&file);
            }
        }
        let open_reader = || -> Result<Connection> {
            let connection = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )
            .map_err(storage)?;
            configure(&connection)?;
            Ok(connection)
        };
        let readers = (0..READERS)
            .map(|_| open_reader().map(Mutex::new))
            .collect::<Result<Vec<_>>>()?;
        Ok(SqliteStore {
            writer: Mutex::new(writer),
            readers,
            next_reader: AtomicUsize::new(0),
            watcher: Mutex::new(open_reader()?),
            path: Some(path.to_owned()),
        })
    }

    /// A private in-memory workspace, for tests.
    pub fn in_memory() -> Result<Self> {
        // A named database of the memory VFS, shared by the writer and the watcher: a private in-memory
        // database per connection would leave the watcher on an empty one whose `data_version` never moves.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "file:/waypoint-{}-{}?vfs=memdb",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let open = || {
            Connection::open_with_flags(
                &name,
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_URI,
            )
            .map_err(storage)
        };
        let mut writer = open()?;
        configure(&writer)?;
        migrate(&mut writer)?;
        let watcher = open()?;
        configure(&watcher)?;
        Ok(SqliteStore {
            writer: Mutex::new(writer),
            readers: Vec::new(),
            next_reader: AtomicUsize::new(0),
            watcher: Mutex::new(watcher),
            path: None,
        })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Copies the whole workspace into `target` with `VACUUM INTO`: a consistent snapshot, even while in use.
    pub fn snapshot_to(&self, target: &Path) -> Result<()> {
        self.snapshot_through(target, &partial_path(target))
    }

    fn snapshot_through(&self, target: &Path, partial: &Path) -> Result<()> {
        // SQLite takes the name as UTF-8 text: a lossy one would write the copy to another file and leave
        // the empty one created below to be renamed into a backup that holds nothing.
        let partial_name = partial.to_str().ok_or_else(|| {
            Error::Storage(format!(
                "cannot write a backup to {}: the path is not valid UTF-8",
                target.display()
            ))
        })?;
        let connection = self
            .writer
            .lock()
            .map_err(|_| Error::Storage("poisoned connection".into()))?;
        // Written under a temporary name and renamed once complete: a copy that fails half way (disk full,
        // I/O error) never stands as a backup, nor counts as today's. VACUUM INTO accepts an empty file:
        // created private, the copy is never readable by others.
        let _ = std::fs::remove_file(partial);
        create_private(partial)?;
        let copied = connection
            .execute("VACUUM INTO ?1", [partial_name])
            .map_err(storage)
            .and_then(|_| {
                restrict_permissions(partial);
                std::fs::rename(partial, target)
                    .map_err(|e| Error::Storage(format!("cannot write {}: {e}", target.display())))
            });
        if copied.is_err() {
            let _ = std::fs::remove_file(partial);
        }
        copied
    }

    /// Runs `PRAGMA integrity_check` and returns the problems found (empty when healthy).
    pub fn integrity_check(&self) -> Result<Vec<String>> {
        let connection = self
            .writer
            .lock()
            .map_err(|_| Error::Storage("poisoned connection".into()))?;
        let mut statement = connection.prepare("PRAGMA integrity_check").map_err(storage)?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(storage)?;
        let problems: Vec<String> = rows.collect::<rusqlite::Result<_>>().map_err(storage)?;
        Ok(problems.into_iter().filter(|p| p != "ok").collect())
    }

    /// Every table, index, view and trigger of the file, by type, name and SQL: what a restore compares
    /// with the schema this version writes. SQLite's own tables (`sqlite_sequence`, statistics) are left out.
    pub fn schema_objects(&self) -> Result<std::collections::BTreeSet<(String, String, String)>> {
        let connection = self
            .writer
            .lock()
            .map_err(|_| Error::Storage("poisoned connection".into()))?;
        let mut statement = connection
            .prepare(
                "SELECT type, name, ifnull(sql, '') FROM sqlite_master WHERE name NOT LIKE 'sqlite\\_%' ESCAPE '\\'",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .map_err(storage)?;
        rows.collect::<rusqlite::Result<_>>().map_err(storage)
    }

    pub fn schema_version(&self) -> Result<usize> {
        let connection = self
            .writer
            .lock()
            .map_err(|_| Error::Storage("poisoned connection".into()))?;
        connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(storage)
    }
}

/// `waypoint.db-wal` beside `waypoint.db`.
pub(crate) fn side_file(database: &Path, suffix: &str) -> PathBuf {
    let mut name = database.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// A temporary copy beside `target` that no other snapshot uses: the application and `waypoint mcp` take
/// the same daily backup, and a shared name lets one remove or overwrite the copy the other is writing.
/// The process id keeps two programs apart, the counter two stores of one program.
fn partial_path(target: &Path) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    side_file(
        target,
        &format!(
            ".{}.{}.partial",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ),
    )
}

/// Creates `path` empty and readable by its owner only, unless it exists already.
fn create_private(path: &Path) -> Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    match options.open(path) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(Error::Storage(format!("cannot create {}: {error}", path.display()))),
    }
}

/// The workspace holds what the person types: only its owner may read the file.
fn restrict_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

impl Store for SqliteStore {
    fn read(&self, work: &mut dyn FnMut(&dyn Tx) -> Result<()>) -> Result<()> {
        let slot = if self.readers.is_empty() {
            &self.writer
        } else {
            &self.readers[self.next_reader.fetch_add(1, Ordering::Relaxed) % self.readers.len()]
        };
        let mut connection = slot.lock().map_err(|_| Error::Storage("poisoned connection".into()))?;
        // A deferred transaction gives the whole read one consistent snapshot.
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(storage)?;
        work(&SqliteTx { conn: &tx })?;
        tx.commit().map_err(storage)
    }

    fn write(&self, work: &mut dyn FnMut(&mut dyn Tx) -> Result<()>) -> Result<()> {
        let mut connection = self
            .writer
            .lock()
            .map_err(|_| Error::Storage("poisoned connection".into()))?;
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        work(&mut SqliteTx { conn: &tx })?;
        tx.commit().map_err(storage)
    }

    fn data_version(&self) -> Result<i64> {
        let connection = self
            .watcher
            .lock()
            .map_err(|_| Error::Storage("poisoned connection".into()))?;
        connection
            .query_row("PRAGMA data_version", [], |row| row.get(0))
            .map_err(storage)
    }
}

#[cfg(test)]
mod tests;
