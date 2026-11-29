// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The `waypoint` command bundled with the application, and its link into the `PATH`.

use waypoint_api::ErrorBody;

use crate::error::internal;

/// Where the bundled `waypoint` binary sits, for the MCP command the settings show.
pub fn cli_path() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let name = if cfg!(windows) { "waypoint.exe" } else { "waypoint" };
    let path = exe.parent()?.join(name);
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

/// Links `source` as `<dir>/waypoint`; `None` when that folder cannot take the link.
#[cfg(unix)]
fn link_into(dir: &std::path::Path, source: &str) -> Option<std::path::PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let link = dir.join("waypoint");
    if link.symlink_metadata().is_ok() {
        // Only a link we would have written is replaced: a real file or the link of another tool
        // there is someone else's.
        let target = std::fs::read_link(&link).ok()?;
        if !is_our_link(&target, std::path::Path::new(source)) {
            return None;
        }
        std::fs::remove_file(&link).ok()?;
    }
    std::os::unix::fs::symlink(source, &link).ok()?;
    Some(link)
}

/// A link to this binary, or to the binary of a bundle of the same name: an earlier copy of the
/// application, moved or replaced since.
#[cfg(unix)]
fn is_our_link(target: &std::path::Path, source: &std::path::Path) -> bool {
    fn bundle(path: &std::path::Path) -> Option<&std::ffi::OsStr> {
        path.ancestors()
            .filter_map(|a| a.file_name())
            .find(|name| name.to_string_lossy().ends_with(".app"))
    }
    target == source
        || (target.file_name() == source.file_name() && bundle(target).is_some() && bundle(target) == bundle(source))
}

/// Links the bundled CLI into a folder of the `PATH`: `/usr/local/bin` when writable, else
/// `~/.local/bin`. The front asks for confirmation first. Returns the link written.
#[tauri::command]
pub fn install_cli() -> Result<String, ErrorBody> {
    let source = cli_path().ok_or_else(|| internal("the waypoint command is not bundled with this build"))?;
    #[cfg(unix)]
    {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let candidates = [
            Some(std::path::PathBuf::from("/usr/local/bin")),
            home.map(|h| h.join(".local/bin")),
        ];
        candidates
            .into_iter()
            .flatten()
            .find_map(|dir| link_into(&dir, &source))
            .map(|link| link.to_string_lossy().into_owned())
            .ok_or_else(|| internal(format!("no writable folder of the PATH: link {source} yourself")))
    }
    #[cfg(not(unix))]
    {
        Err(internal(format!("add the folder of {source} to your PATH")))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::link_into;

    #[test]
    fn a_link_is_written_or_replaced_but_never_over_a_real_file() {
        let dir = tempfile::tempdir().expect("dir");
        let source = dir.path().join("waypoint-bundled");
        std::fs::write(&source, b"").expect("source");
        let source = source.to_string_lossy().into_owned();

        let bin = dir.path().join("bin");
        let link = link_into(&bin, &source).expect("written");
        assert_eq!(std::fs::read_link(&link).expect("link").to_string_lossy(), source);
        assert!(link_into(&bin, &source).is_some(), "our own link is replaced");

        let taken = dir.path().join("taken");
        std::fs::create_dir_all(&taken).expect("dir");
        std::fs::write(taken.join("waypoint"), b"someone else").expect("file");
        assert!(link_into(&taken, &source).is_none());
        assert_eq!(std::fs::read(taken.join("waypoint")).expect("kept"), b"someone else");

        let foreign = dir.path().join("foreign");
        std::fs::create_dir_all(&foreign).expect("dir");
        let other = dir.path().join("other-tool/bin/waypoint");
        std::os::unix::fs::symlink(&other, foreign.join("waypoint")).expect("foreign link");
        assert!(
            link_into(&foreign, &source).is_none(),
            "the link of another tool is kept"
        );
        assert_eq!(std::fs::read_link(foreign.join("waypoint")).expect("kept"), other);
    }

    #[test]
    fn a_link_into_an_earlier_copy_of_the_bundle_is_ours() {
        use super::is_our_link;
        use std::path::Path;
        let source = Path::new("/Applications/Waypoint.app/Contents/MacOS/waypoint");
        assert!(is_our_link(source, source));
        assert!(is_our_link(
            Path::new("/Users/demo/Downloads/Waypoint.app/Contents/MacOS/waypoint"),
            source
        ));
        assert!(!is_our_link(
            Path::new("/opt/homebrew/Cellar/waypoint/1.0/bin/waypoint"),
            source
        ));
        assert!(!is_our_link(
            Path::new("/Applications/Other.app/Contents/MacOS/waypoint"),
            source
        ));
    }
}
