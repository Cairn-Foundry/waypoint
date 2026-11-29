// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The `waypoint` binary: the MCP server, the markdown export, backups and the doctor.

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use waypoint_core::Workspace;
use waypoint_export::ExportOptions;
use waypoint_store_sqlite::{SqliteStore, account, backup, paths};

mod remote;
mod secret;

const USAGE: &str = "Waypoint, by Cairn Foundry - plan projects in milestones and tickets, served over MCP.

Usage:
  waypoint mcp [--actor <handle>]                     Serve MCP on stdio (works with the app closed)
  waypoint mcp --profile <name>                       Serve MCP on stdio for a remote server profile
  waypoint profile add <name> <url> --handle <handle>
                                                      Sign in to a server as its member (password from
                                                      WAYPOINT_PASSWORD or stdin): for the app and MCP
  waypoint profile add <name> <url> [--token]         Add an agent profile, for MCP only (personal access
                                                      token from WAYPOINT_TOKEN or stdin)
  waypoint profile list | remove <name>
  waypoint export [--project KEY] [--include-archived] <dir>
                                                      Write a markdown export into <dir>/waypoint-export
  waypoint backup                                     Write a backup of the workspace now
  waypoint doctor                                     Check the workspace and list its backups
  waypoint doctor --restore <backup-file> --yes       Replace the workspace with a backup
  waypoint --version | --help

The workspace is the file WAYPOINT_DB when set, else waypoint.db in the data folder of the application.";

struct Failure(String, u8);

fn usage(message: impl Into<String>) -> Failure {
    Failure(format!("{}\n\n{USAGE}", message.into()), 2)
}

fn fail(error: impl std::fmt::Display) -> Failure {
    Failure(error.to_string(), 1)
}

fn database() -> Result<PathBuf, Failure> {
    paths::database_path().ok_or_else(|| fail("cannot find the data folder: set WAYPOINT_DB to the workspace file"))
}

/// Opens a workspace that must exist already: a mistyped `WAYPOINT_DB` must not create an empty one, which
/// an export would then write over the earlier one.
fn open_existing(path: &Path) -> Result<(Arc<SqliteStore>, Workspace), Failure> {
    if !path.is_file() {
        return Err(fail(format!(
            "no workspace at {}: check WAYPOINT_DB, or open the application once",
            path.display()
        )));
    }
    open(path)
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// Opens the workspace, creating and seeding it on first use.
fn open(path: &Path) -> Result<(Arc<SqliteStore>, Workspace), Failure> {
    let store = Arc::new(SqliteStore::open(path).map_err(fail)?);
    let ws = Workspace::new(store.clone());
    let language = sys_locale::get_locale().or_else(|| env("LANG")).unwrap_or_default();
    let name = account::person_name();
    ws.initialize(if language.starts_with("fr") { "fr" } else { "en" }, &name)
        .map_err(fail)?;
    Ok((store, ws))
}

fn now_stamp(with_time: bool) -> String {
    let now = chrono::Utc::now();
    if with_time {
        backup::stamp(now)
    } else {
        backup::day(now)
    }
}

fn mcp(args: &[String]) -> Result<(), Failure> {
    let actor = match args {
        [] => None,
        [flag, handle] if flag == "--actor" && !handle.starts_with('-') => Some(handle.clone()),
        [flag, name] if flag == "--profile" && !name.starts_with('-') => {
            let profiles = remote::load().map_err(fail)?;
            let profile = profiles
                .get(name)
                .ok_or_else(|| fail(format!("no profile {name}: see `waypoint profile list`")))?;
            // A profile saved before the address rules were tight never sends its token in clear.
            remote::check_url(&profile.url).map_err(fail)?;
            let stdin = std::io::stdin();
            return remote::bridge(
                &remote::agent(remote::GLOBAL_TIMEOUT),
                profile,
                stdin.lock(),
                std::io::stdout().lock(),
            )
            .map_err(fail);
        }
        _ => return Err(usage("mcp takes --actor <handle> or --profile <name>")),
    };
    let path = database()?;
    let (store, ws) = open(&path)?;
    // The daily backup rides on the first MCP start of the day; a failure must never stop the server.
    if let Err(error) = backup::daily(&store, &backup::backup_dir(&path), &now_stamp(false)) {
        eprintln!("waypoint: daily backup skipped: {error}");
    }
    waypoint_mcp::run_stdio(ws, actor).map_err(fail)
}

fn export(args: &[String]) -> Result<(), Failure> {
    let mut options = ExportOptions::default();
    let mut target = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--project" => options.project = Some(rest.next().ok_or_else(|| usage("--project needs a key"))?.clone()),
            "--include-archived" => options.include_archived = true,
            flag if flag.starts_with('-') => return Err(usage(format!("unknown option {flag}"))),
            dir if target.is_none() => target = Some(PathBuf::from(dir)),
            _ => return Err(usage("export takes one folder")),
        }
    }
    let target = target.ok_or_else(|| usage("export needs a folder"))?;
    let (_, ws) = open_existing(&database()?)?;
    let result = waypoint_export::export(&ws, &target, &options).map_err(fail)?;
    println!("{} files written to {}", result.files, result.directory);
    Ok(())
}

fn backup_now(args: &[String]) -> Result<(), Failure> {
    if !args.is_empty() {
        return Err(usage("backup takes no argument"));
    }
    let path = database()?;
    let (store, _) = open_existing(&path)?;
    let info = backup::create(&store, &backup::backup_dir(&path), &now_stamp(true)).map_err(fail)?;
    println!("backup written to {} ({} bytes)", info.path, info.size_bytes);
    Ok(())
}

fn doctor(args: &[String]) -> Result<(), Failure> {
    let path = database()?;
    let backups = backup::backup_dir(&path);
    match args {
        [] => {}
        [flag, file, yes] if flag == "--restore" && yes == "--yes" => return restore(&path, &backups, Path::new(file)),
        [flag, file] if flag == "--restore" => {
            println!("This replaces {} with {}.", path.display(), file);
            println!("Close the application and every MCP client first, then run it again with --yes.");
            return Err(Failure(String::new(), 1));
        }
        _ => return Err(usage("doctor takes only --restore <backup-file> [--yes]")),
    }
    println!("workspace  {}", path.display());
    let size = std::fs::metadata(&path).map(|m| m.len()).ok();
    let (store, ws) = open(&path)?;
    match size {
        Some(size) => println!("size       {size} bytes"),
        None => println!("size       new workspace, created now"),
    }
    println!("schema     version {}", store.schema_version().map_err(fail)?);
    let problems = store.integrity_check().map_err(fail)?;
    if problems.is_empty() {
        println!("integrity  ok");
    } else {
        println!("integrity  {} problems:", problems.len());
        for problem in &problems {
            println!("  - {problem}");
        }
    }
    let projects = ws.list_projects(true).map_err(fail)?;
    let tickets: u32 = projects
        .iter()
        .map(|p| p.counts.open() + p.counts.done + p.counts.cancelled)
        .sum();
    println!("content    {} projects, {tickets} tickets in projects", projects.len());
    let found = backup::list(&backups);
    println!("backups    {} in {}", found.len(), backups.display());
    for info in &found {
        println!("  {}  {} bytes  {}", info.created_at, info.size_bytes, info.path);
    }
    if !problems.is_empty() {
        return Err(Failure(
            "the workspace is damaged: restore a backup with `waypoint doctor --restore <file> --yes`".into(),
            1,
        ));
    }
    Ok(())
}

fn restore(path: &Path, backups: &Path, file: &Path) -> Result<(), Failure> {
    // Checked first: a refused file must not write a copy that pushes a good backup out of the rotation.
    let candidate = backup::candidate(file, path).map_err(fail)?;
    // Read before any connection opens the files: SQLite removes a WAL it cannot read when its connection
    // closes, and with it the commits a workspace that no longer opens may still hold.
    let raw = path.exists().then(|| RawWorkspace::read(path)).transpose()?;
    backup::ensure_closed(path).map_err(fail)?;
    if let Some(raw) = raw {
        // The current state is kept aside first, so a wrong restore can be undone.
        let stamp = format!("{}-before-restore", now_stamp(true));
        let kept = match SqliteStore::open(path) {
            Ok(store) => backup::create(&store, backups, &stamp).map_err(fail)?.path,
            // A workspace that no longer opens is the case a restore exists for: kept aside as it is. A busy
            // or foreign file is a conflict, not damage, and still stops the restore.
            Err(waypoint_core::Error::Storage(_)) => raw.keep(backups, &stamp)?,
            Err(error) => return Err(fail(error)),
        };
        println!("current workspace saved to {kept}");
    }
    candidate.replace(path).map_err(fail)?;
    println!("workspace restored from {}", file.display());
    Ok(())
}

/// The workspace file and its WAL, byte for byte. The SHM is only an index SQLite rebuilds from the WAL.
struct RawWorkspace {
    database: Vec<u8>,
    wal: Option<Vec<u8>>,
}

impl RawWorkspace {
    fn read(path: &Path) -> Result<Self, Failure> {
        let mut wal = path.as_os_str().to_owned();
        wal.push("-wal");
        let wal = match std::fs::read(&wal) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(fail(error)),
        };
        Ok(RawWorkspace {
            database: std::fs::read(path).map_err(fail)?,
            wal,
        })
    }

    /// Writes the copy into the backups, readable by its owner only, its WAL beside it.
    fn keep(&self, backups: &Path, stamp: &str) -> Result<String, Failure> {
        std::fs::create_dir_all(backups).map_err(fail)?;
        let target = backups.join(format!("waypoint-{stamp}.db"));
        write_private(&target, &self.database)?;
        if let Some(wal) = &self.wal {
            let mut wal_copy = target.as_os_str().to_owned();
            wal_copy.push("-wal");
            write_private(Path::new(&wal_copy), wal)?;
        }
        Ok(target.to_string_lossy().into_owned())
    }
}

fn write_private(target: &Path, bytes: &[u8]) -> Result<(), Failure> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(target)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(fail)
}

fn profile(args: &[String]) -> Result<(), Failure> {
    // Read first, so a damaged file stops the command before a prompt or a sign-in; a change reads it
    // again under the lock when it saves.
    let profiles = remote::load().map_err(fail)?;
    match args {
        [command, name, url, how @ ..] if command == "add" => {
            let url = remote::check_url(url).map_err(fail)?;
            let token = match how {
                [flag, handle] if flag == "--handle" && !handle.starts_with('-') => {
                    let password = read_secret("WAYPOINT_PASSWORD", "Password: ")?;
                    let agent = remote::agent(remote::GLOBAL_TIMEOUT);
                    remote::sign_in(&agent, &url, handle.trim(), &password).map_err(fail)?
                }
                [] => read_token()?,
                [flag] if flag == "--token" => read_token()?,
                _ => return Err(usage("profile add takes --handle <handle> or --token")),
            };
            let profile = remote::Profile { url, token };
            let kind = profile.kind();
            let fresh = profile.token.clone();
            let replaced = remote::update(|all| Ok(all.insert(name.clone(), profile))).map_err(fail)?;
            if let Some(old) = replaced.filter(|old| old.token != fresh) {
                sign_out(name, &old);
            }
            match kind {
                remote::ProfileKind::Session => println!(
                    "profile {name} signed in; open it in the application, or connect a client with `waypoint mcp --profile {name}`"
                ),
                remote::ProfileKind::AgentToken => {
                    println!("profile {name} saved; connect a client with `waypoint mcp --profile {name}`")
                }
            }
            Ok(())
        }
        [command] if command == "list" => {
            for (name, profile) in &profiles {
                let kind = match profile.kind() {
                    remote::ProfileKind::Session => "session",
                    remote::ProfileKind::AgentToken => "agent token",
                };
                println!("{name:<20} {kind:<12} {}", profile.url);
            }
            Ok(())
        }
        [command, name] if command == "remove" => {
            let removed =
                remote::update(|all| all.remove(name).ok_or_else(|| format!("no profile {name}"))).map_err(fail)?;
            sign_out(name, &removed);
            println!("profile {name} removed");
            Ok(())
        }
        _ => Err(usage(
            "profile takes add <name> <url> [--handle <handle> | --token], list or remove <name>",
        )),
    }
}

/// Ends the session of a profile the file no longer holds. Best effort, after the file changed: a
/// server out of reach never keeps a profile from going, it only leaves a warning.
fn sign_out(name: &str, profile: &remote::Profile) {
    let agent = remote::agent(std::time::Duration::from_secs(5));
    if let Err(reason) = remote::sign_out(&agent, profile) {
        eprintln!("waypoint: could not end the session of the former profile {name} on its server: {reason}");
    }
}

fn read_token() -> Result<String, Failure> {
    let token = read_secret("WAYPOINT_TOKEN", "Token: ")?.trim().to_owned();
    if !token.starts_with("wpt_") {
        return Err(fail(
            "a personal access token starts with wpt_: create one in the settings of the server",
        ));
    }
    Ok(token)
}

/// A secret from its environment variable, else one line of stdin, typed without echo on a terminal.
/// Never an argument: the command line of a process is visible to every user of the machine.
fn read_secret(variable: &str, prompt: &str) -> Result<String, Failure> {
    if let Some(secret) = env(variable) {
        return Ok(secret);
    }
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        let mut line = String::new();
        stdin.lock().read_line(&mut line).map_err(fail)?;
        return Ok(line.trim_end_matches(['\r', '\n']).to_owned());
    }
    eprint!("{prompt}");
    std::io::stderr().flush().map_err(fail)?;
    let typed = secret::read_hidden();
    eprintln!();
    // The exit status of a command a person interrupted with Ctrl-C.
    typed.map_err(fail)?.ok_or_else(|| Failure("cancelled".into(), 130))
}

fn run(args: &[String]) -> Result<(), Failure> {
    match args.split_first() {
        None => Err(usage("no command given")),
        Some((command, rest)) => match command.as_str() {
            "mcp" => mcp(rest),
            "export" => export(rest),
            "backup" => backup_now(rest),
            "doctor" => doctor(rest),
            "profile" => profile(rest),
            "--version" | "-V" | "version" => {
                println!("waypoint {}", env!("CARGO_PKG_VERSION"));
                Ok(())
            }
            "--help" | "-h" | "help" => {
                println!("{USAGE}");
                Ok(())
            }
            other => Err(usage(format!("unknown command {other}"))),
        },
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure(message, code)) => {
            if !message.is_empty() {
                eprintln!("waypoint: {message}");
            }
            ExitCode::from(code)
        }
    }
}
