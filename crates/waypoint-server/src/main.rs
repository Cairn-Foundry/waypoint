// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The `waypoint-server` binary: `serve`, and the `user` commands that manage its members.

use std::io::{BufRead, IsTerminal, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use waypoint_core::Workspace;
use waypoint_server::auth::AuthStore;
use waypoint_server::{AppState, Config, router};
use waypoint_store_sqlite::{SqliteStore, backup};

const USAGE: &str = "Waypoint server, by Cairn Foundry - the shared workspace over HTTP, MCP included.

Usage:
  waypoint-server serve [--bind 127.0.0.1:8470] [--data <dir>] [--web <dir>] [--public-url <url>]
  waypoint-server user add <handle> --name \"<display name>\" [--admin]
  waypoint-server user list
  waypoint-server user passwd <handle>
  waypoint-server user disable <handle>
  waypoint-server health [--bind <address>]           Exit 0 when the running server answers
  waypoint-server --version | --help

Each option has an environment twin: WAYPOINT_BIND, WAYPOINT_DATA (default ./waypoint-data),
WAYPOINT_WEB, WAYPOINT_PUBLIC_URL. Passwords are read from WAYPOINT_PASSWORD or from the standard
input, never from the command line.";

struct Failure(String, u8);

fn usage(message: impl Into<String>) -> Failure {
    Failure(format!("{}\n\n{USAGE}", message.into()), 2)
}

fn fail(error: impl std::fmt::Display) -> Failure {
    Failure(error.to_string(), 1)
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// Splits `--flag value` options from the positional arguments.
struct Args {
    positional: Vec<String>,
    options: Vec<(String, Option<String>)>,
}

fn parse(args: &[String], with_value: &[&str], switches: &[&str]) -> Result<Args, Failure> {
    let mut out = Args {
        positional: Vec::new(),
        options: Vec::new(),
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if with_value.contains(&arg.as_str()) {
            let value = rest.next().ok_or_else(|| usage(format!("{arg} needs a value")))?;
            out.options.push((arg.clone(), Some(value.clone())));
        } else if switches.contains(&arg.as_str()) {
            out.options.push((arg.clone(), None));
        } else if arg.starts_with('-') {
            return Err(usage(format!("unknown option {arg}")));
        } else {
            out.positional.push(arg.clone());
        }
    }
    Ok(out)
}

impl Args {
    fn value(&self, name: &str) -> Option<String> {
        self.options
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .and_then(|(_, v)| v.clone())
    }

    fn has(&self, name: &str) -> bool {
        self.options.iter().any(|(n, _)| n == name)
    }
}

fn data_dir(args: &Args) -> PathBuf {
    args.value("--data")
        .or_else(|| env("WAYPOINT_DATA"))
        .map_or_else(|| PathBuf::from("waypoint-data"), PathBuf::from)
}

fn open(data: &Path) -> Result<(Arc<SqliteStore>, Workspace, Arc<AuthStore>), Failure> {
    std::fs::create_dir_all(data).map_err(|e| fail(format!("cannot create {}: {e}", data.display())))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(data, std::fs::Permissions::from_mode(0o700));
    }
    let store = Arc::new(SqliteStore::open(&data.join("waypoint.db")).map_err(fail)?);
    let ws = Workspace::new(store.clone());
    let language = env("WAYPOINT_LANGUAGE").unwrap_or_else(|| "en".into());
    ws.seed(&language).map_err(fail)?;
    let auth = Arc::new(AuthStore::open(&data.join("auth.db")).map_err(fail)?);
    Ok((store, ws, auth))
}

fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

/// The workspace and the credentials, both copied once a day into `<data>/backups`.
fn daily_backup(store: &SqliteStore, auth: &AuthStore, data: &Path) {
    let dir = data.join("backups");
    match backup::daily(store, &dir, &today()) {
        Ok(Some(info)) => println!("backup written to {}", info.path),
        Ok(None) => {}
        Err(error) => eprintln!("waypoint-server: daily backup skipped: {error}"),
    }
    if let Err(error) = auth.snapshot_daily(&dir, &today()) {
        eprintln!("waypoint-server: credentials backup skipped: {error}");
    }
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut signal) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
}

fn serve(args: &[String]) -> Result<(), Failure> {
    let args = parse(args, &["--bind", "--data", "--web", "--public-url"], &[])?;
    if !args.positional.is_empty() {
        return Err(usage("serve takes only options"));
    }
    let bind = args
        .value("--bind")
        .or_else(|| env("WAYPOINT_BIND"))
        .unwrap_or_else(|| "127.0.0.1:8470".into());
    let bind: SocketAddr = bind
        .parse()
        .map_err(|_| usage(format!("--bind: not an address: {bind}")))?;
    let data = data_dir(&args);
    let web = args.value("--web").or_else(|| env("WAYPOINT_WEB")).map(PathBuf::from);
    let public_url = args.value("--public-url").or_else(|| env("WAYPOINT_PUBLIC_URL"));
    let (store, ws, auth) = open(&data)?;
    daily_backup(&store, &auth, &data);
    if !auth.has_users().map_err(fail)? {
        println!("No member yet: nobody can sign in. Create the first one with:");
        println!("  waypoint-server user add <handle> --name \"<display name>\" --admin");
    }
    match &web {
        Some(dir) if dir.join("index.html").is_file() => println!("serving the web front from {}", dir.display()),
        _ => println!("no web front: build it with `pnpm --filter @waypoint/desktop web:build` and pass --web"),
    }
    if bind.ip().is_loopback() {
        println!("listening on http://{bind} (this machine only; put it behind a TLS proxy to share it)");
    } else {
        println!("listening on http://{bind} (open to the network: serve it over HTTPS through a proxy)");
    }
    let state = AppState::new(
        ws,
        auth.clone(),
        Config {
            web_dir: web,
            public_url,
        },
    );
    let runtime = tokio::runtime::Runtime::new().map_err(fail)?;
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(bind)
            .await
            .map_err(|e| fail(format!("cannot listen on {bind}: {e}")))?;
        let backups = {
            let (store, auth, data) = (store.clone(), auth.clone(), data.clone());
            tokio::spawn(async move {
                let mut every = tokio::time::interval(Duration::from_secs(3600));
                loop {
                    every.tick().await;
                    let (store, auth, data) = (store.clone(), auth.clone(), data.clone());
                    let _ = tokio::task::spawn_blocking(move || daily_backup(&store, &auth, &data)).await;
                }
            })
        };
        let app = router(state).into_make_service_with_connect_info::<SocketAddr>();
        let served = axum::serve(listener, app)
            .with_graceful_shutdown(shutdown())
            .await
            .map_err(fail);
        backups.abort();
        served
    })
}

/// A password from WAYPOINT_PASSWORD, else typed twice on a terminal without echo, else one stdin line.
fn read_password() -> Result<String, Failure> {
    if let Some(password) = env("WAYPOINT_PASSWORD") {
        return Ok(password);
    }
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        let mut line = String::new();
        stdin.lock().read_line(&mut line).map_err(fail)?;
        return Ok(line.trim_end_matches(['\r', '\n']).to_owned());
    }
    let ask = |prompt: &str| -> Result<String, Failure> {
        print!("{prompt}");
        std::io::stdout().flush().map_err(fail)?;
        set_echo(false);
        let mut line = String::new();
        let read = std::io::stdin().lock().read_line(&mut line);
        set_echo(true);
        println!();
        read.map_err(fail)?;
        Ok(line.trim_end_matches(['\r', '\n']).to_owned())
    };
    let first = ask("Password: ")?;
    if ask("Again: ")? != first {
        return Err(fail("the two passwords differ"));
    }
    Ok(first)
}

fn set_echo(on: bool) {
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("stty")
            .arg(if on { "echo" } else { "-echo" })
            .stdin(std::process::Stdio::inherit())
            .status();
    }
    #[cfg(not(unix))]
    let _ = on;
}

fn user(args: &[String]) -> Result<(), Failure> {
    let args = parse(args, &["--name", "--data"], &["--admin"])?;
    let data = data_dir(&args);
    match args
        .positional
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["add", handle] => {
            let name = args.value("--name").ok_or_else(|| usage("user add needs --name"))?;
            let password = read_password()?;
            waypoint_server::auth::check_password(&password).map_err(fail)?;
            let (_, ws, auth) = open(&data)?;
            let actor = ws.create_human(handle, &name).map_err(fail)?;
            auth.add_user(&actor.id, &actor.handle, &password, args.has("--admin"))
                .map_err(fail)?;
            println!("member {} ({}) added", actor.handle, actor.display_name);
            Ok(())
        }
        ["list"] => {
            let (_, ws, auth) = open(&data)?;
            let actors = ws.actors().map_err(fail)?;
            for user in auth.users().map_err(fail)? {
                let name = actors
                    .iter()
                    .find(|a| a.id == user.actor_id)
                    .map_or("", |a| a.display_name.as_str());
                let role = if user.is_admin { "admin" } else { "member" };
                let state = if user.disabled_at.is_some() {
                    "disabled"
                } else {
                    "active"
                };
                println!("{:<24} {:<32} {role:<7} {state}", user.handle, name);
            }
            Ok(())
        }
        ["passwd", handle] => {
            let password = read_password()?;
            let (_, _, auth) = open(&data)?;
            auth.set_password(handle, &password).map_err(fail)?;
            println!("password of {handle} changed; its sessions are signed out");
            Ok(())
        }
        ["disable", handle] => {
            let (_, _, auth) = open(&data)?;
            auth.disable(handle).map_err(fail)?;
            println!("{handle} is disabled: sessions ended, tokens revoked");
            Ok(())
        }
        _ => Err(usage("user takes add, list, passwd or disable")),
    }
}

/// Asks a running server for `/api/health`, for container health checks that ship no HTTP client.
fn health(args: &[String]) -> Result<(), Failure> {
    use std::io::Read;
    let args = parse(args, &["--bind"], &[])?;
    let bind = args
        .value("--bind")
        .or_else(|| env("WAYPOINT_BIND"))
        .unwrap_or_else(|| "127.0.0.1:8470".into());
    let mut address: SocketAddr = bind
        .parse()
        .map_err(|_| usage(format!("--bind: not an address: {bind}")))?;
    if address.ip().is_unspecified() {
        address.set_ip(std::net::Ipv4Addr::LOCALHOST.into());
    }
    let mut stream = std::net::TcpStream::connect_timeout(&address, Duration::from_secs(3)).map_err(fail)?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).map_err(fail)?;
    stream
        .write_all(b"GET /api/health HTTP/1.0\r\nHost: localhost\r\n\r\n")
        .map_err(fail)?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).map_err(fail)?;
    if answer.starts_with("HTTP/1.0 200") || answer.starts_with("HTTP/1.1 200") {
        println!("ok");
        Ok(())
    } else {
        Err(fail("the server is not healthy"))
    }
}

fn run(args: &[String]) -> Result<(), Failure> {
    match args.first().map(String::as_str) {
        Some("serve") => serve(&args[1..]),
        Some("user") => user(&args[1..]),
        Some("health") => health(&args[1..]),
        Some("--version" | "-V") => {
            println!("waypoint-server {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--help" | "-h") => {
            println!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(usage(format!("unknown command {other}"))),
        None => Err(usage("a command is needed")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure(message, code)) => {
            if !message.is_empty() {
                eprintln!("waypoint-server: {message}");
            }
            ExitCode::from(code)
        }
    }
}
