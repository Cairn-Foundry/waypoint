// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The real `waypoint` binary on a throwaway workspace. Every name and value here is invented.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

fn waypoint(db: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_waypoint"));
    command
        .env("WAYPOINT_DB", db)
        .env("LANG", "en_US.UTF-8")
        .env("USER", "sam-example");
    command
}

struct Mcp {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Mcp {
    fn start(db: &Path, client: &str) -> Self {
        let mut child = waypoint(db)
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn");
        let input = child.stdin.take().expect("stdin");
        let output = BufReader::new(child.stdout.take().expect("stdout"));
        let mut mcp = Mcp { child, input, output };
        mcp.send(json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "clientInfo": { "name": client } } }));
        assert_eq!(mcp.read()["result"]["serverInfo"]["name"], "waypoint");
        mcp.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        mcp
    }

    fn send(&mut self, message: Value) {
        writeln!(self.input, "{message}").expect("write");
        self.input.flush().expect("flush");
    }

    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).expect("read");
        serde_json::from_str(&line).expect("json")
    }

    fn call(&mut self, id: u64, name: &str, arguments: Value) -> Value {
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } }));
        self.read()["result"].clone()
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn seed(db: &Path, tickets: usize) {
    let mut mcp = Mcp::start(db, "demo-planner");
    assert_eq!(
        mcp.call(1, "create_project", json!({ "key": "DEMO", "name": "Demo" }))["isError"],
        false
    );
    let list: Vec<Value> = (0..tickets)
        .map(|i| json!({ "title": format!("Task {i}"), "description": "Context.", "acceptance_criteria": ["Done"], "status": "ready" }))
        .collect();
    assert_eq!(
        mcp.call(2, "create_tickets", json!({ "project": "DEMO", "tickets": list }))["isError"],
        false
    );
}

#[test]
fn two_processes_never_claim_the_same_ticket() {
    let dir = tempfile::tempdir().expect("dir");
    let db = dir.path().join("waypoint.db");
    seed(&db, 10);
    let mut first = Mcp::start(&db, "agent-one");
    let mut second = Mcp::start(&db, "agent-two");
    for n in 1..=10 {
        let request = |id: u64| json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": "claim_ticket", "arguments": { "key": format!("DEMO-{n}") } } });
        // Both requests are in flight before either answer is read.
        first.send(request(n));
        second.send(request(n));
        let answers = [first.read()["result"].clone(), second.read()["result"].clone()];
        let wins = answers.iter().filter(|a| a["isError"] == false).count();
        assert_eq!(wins, 1, "DEMO-{n}: {answers:?}");
        let loser = answers.iter().find(|a| a["isError"] == true).expect("loser");
        assert_eq!(loser["structuredContent"]["code"], "already_claimed");
    }
}

#[test]
fn works_with_the_app_closed_and_exports_backs_up_and_doctors() {
    let dir = tempfile::tempdir().expect("dir");
    let db = dir.path().join("data").join("waypoint.db");
    seed(&db, 3);
    assert!(db.exists(), "the MCP server created the workspace on its own");
    let backups = db.parent().expect("parent").join("backups");
    assert_eq!(
        std::fs::read_dir(&backups).expect("backups").count(),
        1,
        "the daily backup ran once"
    );

    let out = dir.path().join("out");
    let export = waypoint(&db)
        .args(["export", "--project", "DEMO"])
        .arg(&out)
        .output()
        .expect("export");
    assert!(export.status.success(), "{}", String::from_utf8_lossy(&export.stderr));
    assert!(out.join("waypoint-export/DEMO/tickets/DEMO-3.md").is_file());

    let backup = waypoint(&db).arg("backup").output().expect("backup");
    assert!(backup.status.success());
    let doctor = waypoint(&db).arg("doctor").output().expect("doctor");
    let report = String::from_utf8_lossy(&doctor.stdout);
    assert!(doctor.status.success(), "{report}");
    assert!(
        report.contains("integrity  ok") && report.contains("1 projects"),
        "{report}"
    );

    let file = std::fs::read_dir(&backups)
        .expect("backups")
        .flatten()
        .next()
        .expect("one")
        .path();
    let unconfirmed = waypoint(&db)
        .args(["doctor", "--restore"])
        .arg(&file)
        .output()
        .expect("restore");
    assert!(!unconfirmed.status.success(), "a restore needs --yes");
    let restored = waypoint(&db)
        .args(["doctor", "--restore"])
        .arg(&file)
        .arg("--yes")
        .output()
        .expect("restore");
    assert!(
        restored.status.success(),
        "{}",
        String::from_utf8_lossy(&restored.stderr)
    );
}

/// A mistyped `WAYPOINT_DB` creates no workspace, and the export it would write leaves the earlier one alone.
#[test]
fn export_and_backup_refuse_a_workspace_that_does_not_exist() {
    let dir = tempfile::tempdir().expect("dir");
    let db = dir.path().join("data").join("waypoint.db");
    seed(&db, 1);
    let out = dir.path().join("out");
    let first = waypoint(&db).arg("export").arg(&out).output().expect("export");
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let typo = dir.path().join("data").join("typo.db");
    let export = waypoint(&typo).arg("export").arg(&out).output().expect("export");
    assert!(!export.status.success());
    assert!(String::from_utf8_lossy(&export.stderr).contains("no workspace"));
    assert!(out.join("waypoint-export/DEMO/project.md").is_file());
    let backup = waypoint(&typo).arg("backup").output().expect("backup");
    assert!(!backup.status.success());
    assert!(!typo.exists());
}

/// The case a restore exists for: the workspace no longer opens. It is kept aside as it is, and the
/// backup takes its place.
#[test]
fn restores_over_a_workspace_that_no_longer_opens() {
    let dir = tempfile::tempdir().expect("dir");
    let db = dir.path().join("data").join("waypoint.db");
    seed(&db, 2);
    let backups = db.parent().expect("parent").join("backups");
    let file = std::fs::read_dir(&backups)
        .expect("backups")
        .flatten()
        .next()
        .expect("one")
        .path();
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(dir.path().join("data").join(format!("waypoint.db{suffix}")));
    }
    std::fs::write(&db, b"not a database at all").expect("damage");

    let restored = waypoint(&db)
        .args(["doctor", "--restore"])
        .arg(&file)
        .arg("--yes")
        .output()
        .expect("restore");
    assert!(
        restored.status.success(),
        "{}",
        String::from_utf8_lossy(&restored.stderr)
    );
    let kept_aside = std::fs::read_dir(&backups)
        .expect("backups")
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with("-before-restore.db"))
        .map(|entry| std::fs::read(entry.path()).expect("read"))
        .collect::<Vec<_>>();
    assert_eq!(kept_aside, vec![b"not a database at all".to_vec()]);
    let doctor = waypoint(&db).arg("doctor").output().expect("doctor");
    assert!(doctor.status.success(), "{}", String::from_utf8_lossy(&doctor.stdout));
}

/// A workspace that no longer opens may still hold commits in its WAL, as a client stopped abruptly
/// leaves them: the copy kept aside carries that WAL, byte for byte, beside the file.
#[test]
fn the_raw_copy_a_restore_keeps_aside_carries_the_wal() {
    let dir = tempfile::tempdir().expect("dir");
    let db = dir.path().join("waypoint.db");
    seed(&db, 2);
    let backups = db.parent().expect("parent").join("backups");
    let file = std::fs::read_dir(&backups)
        .expect("backups")
        .flatten()
        .next()
        .expect("one")
        .path();
    // A WAL SQLite can read would open the workspace and go into a regular backup: only one it cannot
    // read leaves the file unopenable, which is the case of the raw copy.
    let _ = std::fs::remove_file(dir.path().join("waypoint.db-shm"));
    let wal_bytes = b"frames a stopped client left behind".to_vec();
    std::fs::write(dir.path().join("waypoint.db-wal"), &wal_bytes).expect("wal");
    std::fs::write(&db, b"not a database at all").expect("damage");

    let restored = waypoint(&db)
        .args(["doctor", "--restore"])
        .arg(&file)
        .arg("--yes")
        .output()
        .expect("restore");
    let report = String::from_utf8_lossy(&restored.stdout);
    assert!(
        restored.status.success(),
        "{}",
        String::from_utf8_lossy(&restored.stderr)
    );
    let kept = report
        .lines()
        .find_map(|line| line.strip_prefix("current workspace saved to "))
        .expect("the copy kept aside");
    assert_eq!(std::fs::read(kept).expect("read"), b"not a database at all");
    assert_eq!(
        std::fs::read(format!("{kept}-wal")).expect("the WAL kept aside"),
        wal_bytes
    );
}

/// An MCP client still has the workspace open: the restore is refused before anything is written, the
/// client goes on working, and the restore goes through once it is closed.
#[test]
fn refuses_to_restore_while_an_mcp_client_has_the_workspace_open() {
    let dir = tempfile::tempdir().expect("dir");
    let db = dir.path().join("waypoint.db");
    seed(&db, 1);
    let backups = db.parent().expect("parent").join("backups");
    let file = std::fs::read_dir(&backups)
        .expect("backups")
        .flatten()
        .next()
        .expect("one")
        .path();
    let mut client = Mcp::start(&db, "demo-agent");
    assert_eq!(client.call(1, "list_projects", json!({}))["isError"], false);

    let refused = waypoint(&db)
        .args(["doctor", "--restore"])
        .arg(&file)
        .arg("--yes")
        .output()
        .expect("restore");
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success(), "restored under an open client");
    assert!(stderr.contains("close the application"), "{stderr}");
    assert_eq!(
        std::fs::read_dir(&backups).expect("backups").count(),
        1,
        "nothing kept aside"
    );
    let created = client.call(
        2,
        "create_tickets",
        json!({ "project": "DEMO", "tickets": [{ "title": "After" }] }),
    );
    assert_eq!(created["isError"], false, "{created}");

    drop(client);
    let restored = waypoint(&db)
        .args(["doctor", "--restore"])
        .arg(&file)
        .arg("--yes")
        .output()
        .expect("restore");
    assert!(
        restored.status.success(),
        "{}",
        String::from_utf8_lossy(&restored.stderr)
    );
}

/// A full rotation of backups that all sort after the one a restore keeps aside: that copy survives
/// the rotation, and the path printed for it holds the workspace as it was.
#[test]
fn the_copy_a_restore_keeps_aside_survives_a_full_rotation() {
    let dir = tempfile::tempdir().expect("dir");
    let db = dir.path().join("waypoint.db");
    seed(&db, 1);
    let backups = db.parent().expect("parent").join("backups");
    let daily = std::fs::read_dir(&backups)
        .expect("backups")
        .flatten()
        .next()
        .expect("one")
        .path();
    for second in 0..7 {
        std::fs::copy(&daily, backups.join(format!("waypoint-2999-01-01T09-00-0{second}.db"))).expect("copy");
    }

    let restored = waypoint(&db)
        .args(["doctor", "--restore"])
        .arg(&daily)
        .arg("--yes")
        .output()
        .expect("restore");
    let report = String::from_utf8_lossy(&restored.stdout);
    assert!(
        restored.status.success(),
        "{}",
        String::from_utf8_lossy(&restored.stderr)
    );
    let kept = report
        .lines()
        .find_map(|line| line.strip_prefix("current workspace saved to "))
        .expect("the copy kept aside");
    assert!(Path::new(kept).is_file(), "{kept} was rotated away");
    assert_eq!(std::fs::read_dir(&backups).expect("backups").count(), 7);
}

#[test]
fn answers_version_help_and_bad_usage() {
    let dir = tempfile::tempdir().expect("dir");
    let db = dir.path().join("waypoint.db");
    let version = waypoint(&db).arg("--version").output().expect("version");
    assert!(String::from_utf8_lossy(&version.stdout).starts_with("waypoint "));
    assert!(waypoint(&db).arg("--help").output().expect("help").status.success());
    let bad = waypoint(&db).arg("fly").output().expect("bad");
    assert_eq!(bad.status.code(), Some(2));
    assert!(!db.exists(), "usage errors never create a workspace");
}
