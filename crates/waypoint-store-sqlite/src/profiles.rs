// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The remote profiles of this machine: a name, a server address and a session or a personal access
//! token, kept next to the workspace and shared by the command line and the desktop application.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

/// The profiles file: `WAYPOINT_PROFILES` when set, else `profiles.json` in the data folder.
pub fn profiles_path() -> Option<PathBuf> {
    std::env::var_os("WAYPOINT_PROFILES")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| crate::paths::data_dir().map(|dir| dir.join("profiles.json")))
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Profile {
    pub url: String,
    pub token: String,
}

/// What the secret of a profile opens on its server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileKind {
    /// A signed-in session (`wps_`): the whole API, so the application and MCP alike.
    Session,
    /// A personal access token (`wpt_`): the server opens only `/mcp` to it.
    AgentToken,
}

impl Profile {
    pub fn kind(&self) -> ProfileKind {
        if self.token.starts_with("wpt_") {
            ProfileKind::AgentToken
        } else {
            ProfileKind::Session
        }
    }
}

pub type Profiles = BTreeMap<String, Profile>;

pub fn load() -> Result<Profiles, String> {
    let path = profiles_path().ok_or("cannot find the data folder: set WAYPOINT_PROFILES")?;
    load_from(&path)
}

fn load_from(path: &std::path::Path) -> Result<Profiles, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{} is not valid: {e}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Profiles::new()),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

/// Writes the profiles readable by their owner only: they hold tokens.
pub fn save(profiles: &Profiles) -> Result<(), String> {
    let path = profiles_path().ok_or("cannot find the data folder: set WAYPOINT_PROFILES")?;
    save_to(&path, profiles)
}

fn save_to(path: &std::path::Path, profiles: &Profiles) -> Result<(), String> {
    save_through(path, &partial_path(path), profiles)
}

/// Changes the profiles as one step for every process of the machine: the file is read again under an
/// exclusive lock and saved before the lock is let go. A load early, a save after a password prompt or a
/// sign-in, would otherwise write back an older copy over what the application changed meanwhile.
pub fn update<T>(change: impl FnOnce(&mut Profiles) -> Result<T, String>) -> Result<T, String> {
    let path = profiles_path().ok_or("cannot find the data folder: set WAYPOINT_PROFILES")?;
    update_at(&path, change)
}

fn update_at<T>(path: &std::path::Path, change: impl FnOnce(&mut Profiles) -> Result<T, String>) -> Result<T, String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // A file of its own: the profiles file is replaced by a rename, which would leave a lock on it behind.
    let mut lock_path = path.as_os_str().to_owned();
    lock_path.push(".lock");
    let lock_path = PathBuf::from(lock_path);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let lock = options
        .open(&lock_path)
        .map_err(|e| format!("cannot open {}: {e}", lock_path.display()))?;
    // Released when `lock` is dropped, a failed change included.
    lock.lock()
        .map_err(|e| format!("cannot lock {}: {e}", lock_path.display()))?;
    let mut profiles = load_from(path)?;
    let out = change(&mut profiles)?;
    save_to(path, &profiles)?;
    Ok(out)
}

/// A copy beside `path` that no other save uses: the process id keeps two programs apart, the counter
/// two threads of one program, which would otherwise truncate each other's copy mid write.
fn partial_path(path: &std::path::Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut partial = path.as_os_str().to_owned();
    partial.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    PathBuf::from(partial)
}

fn save_through(path: &std::path::Path, partial: &std::path::Path, profiles: &Profiles) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(profiles).map_err(|e| e.to_string())? + "\n";
    // Written beside the file and renamed over it: a crash, a full disk or the application and the command
    // line saving at once never leave a truncated file that loses every profile.
    let written = write_private(partial, text.as_bytes())
        .and_then(|()| std::fs::rename(partial, path).map_err(|e| format!("cannot write {}: {e}", path.display())));
    if written.is_err() {
        let _ = std::fs::remove_file(partial);
    }
    written
}

/// Creates `path` readable by its owner only, from its first byte, and writes `bytes` to disk.
fn write_private(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    // The mode of `open` applies only to a new file: one left over from a crash keeps its mode otherwise.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("cannot protect {}: {e}", path.display()))?;
    }
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}

/// The address of a server, with no trailing slash: `https://`, or plain `http://` to this machine only.
/// The host is read as an HTTP client reads it, so `http://localhost@host.example` or
/// `http://localhost.example.com` never pass for this machine and never receive a token in clear.
pub fn check_url(url: &str) -> Result<String, String> {
    let refused = || "the server address must be https:// (or http://localhost for a test)".to_owned();
    let url = url.trim().trim_end_matches('/');
    let (is_https, rest) = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
        (Some(rest), _) => (true, rest),
        (None, Some(rest)) => (false, rest),
        _ => return Err(refused()),
    };
    let authority = rest.split('/').next().unwrap_or_default();
    // A user part, a query or a fragment would change where `{url}/mcp` goes; none has a use here.
    if url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '@' | '?' | '#' | '\\'))
    {
        return Err(refused());
    }
    let (host, port) = match authority.strip_prefix('[') {
        Some(v6) => {
            let (host, after) = v6.split_once(']').ok_or_else(refused)?;
            let port = match after {
                "" => None,
                after => Some(after.strip_prefix(':').ok_or_else(refused)?),
            };
            (host, port)
        }
        None => match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        },
    };
    if host.is_empty() || port.is_some_and(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return Err(refused());
    }
    let is_local = matches!(host.to_ascii_lowercase().as_str(), "localhost" | "127.0.0.1" | "::1");
    if is_https || is_local {
        Ok(url.to_owned())
    } else {
        Err(refused())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_saved_profiles_file_is_private_even_if_it_existed_open() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("profiles.json");
        std::fs::write(&path, "{}\n").expect("file");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("mode");
        let mut profiles = Profiles::new();
        profiles.insert(
            "demo".into(),
            Profile {
                url: "https://waypoint.example.com".into(),
                token: "wpt_demo".into(),
            },
        );
        save_to(&path, &profiles).expect("saved");
        let mode = std::fs::metadata(&path).expect("meta").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    /// The file is replaced whole: a save that cannot complete leaves the previous profiles readable.
    #[test]
    fn a_failed_save_keeps_the_previous_profiles() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("profiles.json");
        let mut profiles = Profiles::new();
        profiles.insert(
            "demo".into(),
            Profile {
                url: "https://waypoint.example.com".into(),
                token: "wpt_demo".into(),
            },
        );
        save_to(&path, &profiles).expect("saved");
        let before = std::fs::read(&path).expect("read");
        // A folder where the temporary copy goes: the save fails before touching the file.
        let blocked = partial_path(&path);
        std::fs::create_dir(&blocked).expect("block");
        profiles.clear();
        assert!(save_through(&path, &blocked, &profiles).is_err());
        assert_eq!(std::fs::read(&path).expect("read"), before);
        std::fs::remove_dir(&blocked).expect("unblock");
        save_to(&path, &profiles).expect("saved");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "{}\n");
        assert_eq!(std::fs::read_dir(dir.path()).expect("dir").count(), 1, "no copy left");
    }

    /// Two threads saving at once each write their own copy: the file is always one whole save.
    #[test]
    fn saves_at_once_never_share_a_copy() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("profiles.json");
        assert_ne!(partial_path(&path), partial_path(&path));
        let saves: Vec<_> = (0..8)
            .map(|n| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let profiles = Profiles::from([(
                        format!("demo-{n}"),
                        Profile {
                            url: "https://waypoint.example.com".into(),
                            token: "x".repeat(64 * 1024),
                        },
                    )]);
                    for _ in 0..10 {
                        save_to(&path, &profiles).expect("saved");
                    }
                })
            })
            .collect();
        for save in saves {
            save.join().expect("joined");
        }
        let saved: Profiles = serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
        assert_eq!(saved.len(), 1);
        assert_eq!(std::fs::read_dir(dir.path()).expect("dir").count(), 1, "no copy left");
    }

    /// Changes made at once each read the file under the lock: none is lost to a save of an older copy.
    #[test]
    fn updates_at_once_keep_every_change() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("profiles.json");
        let updates: Vec<_> = (0..8)
            .map(|n| {
                let path = path.clone();
                std::thread::spawn(move || {
                    update_at(&path, |all| {
                        // Long enough for every other thread to be waiting on the lock.
                        std::thread::sleep(std::time::Duration::from_millis(5));
                        all.insert(
                            format!("demo-{n}"),
                            Profile {
                                url: "https://waypoint.example.com".into(),
                                token: "wpt_demo".into(),
                            },
                        );
                        Ok(())
                    })
                    .expect("updated");
                })
            })
            .collect();
        for update in updates {
            update.join().expect("joined");
        }
        assert_eq!(load_from(&path).expect("load").len(), 8);
        let refused = update_at(&path, |all| {
            all.clear();
            Err::<(), _>("refused".to_owned())
        });
        assert!(refused.is_err());
        assert_eq!(
            load_from(&path).expect("load").len(),
            8,
            "a refused change saves nothing"
        );
    }

    #[test]
    fn only_https_or_this_machine_in_clear() {
        assert_eq!(
            check_url("https://waypoint.example.com/").as_deref(),
            Ok("https://waypoint.example.com")
        );
        assert!(check_url("https://waypoint.example.com:8443/team").is_ok());
        assert!(check_url("http://localhost:3000").is_ok());
        assert!(check_url("http://127.0.0.1").is_ok());
        assert!(check_url("http://[::1]:3000").is_ok());
        for hostile in [
            "http://localhost@attacker.example",
            "http://localhost:9@attacker.example:80",
            "http://localhost.attacker.example",
            "http://127.0.0.1.attacker.example",
            "http://127.0.0.1:80@attacker.example",
            "http://localhost:x",
            "http://localhost:3000/?redirect=x",
            "https://waypoint.example.com#frag",
            "https://user@waypoint.example.com",
            "http://attacker.example",
            "ftp://localhost",
            "http://",
            "localhost",
        ] {
            assert!(check_url(hostile).is_err(), "{hostile} must be refused");
        }
    }
}
