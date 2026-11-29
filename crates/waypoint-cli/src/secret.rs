// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A secret typed on the terminal: read without echo, and the terminal always given back as it was.

use std::io::{self, BufRead, Read};

/// Reads one line typed on the terminal of the standard input, without echo. `None` when the person
/// pressed Ctrl-C.
pub fn read_hidden() -> io::Result<Option<String>> {
    let stdin = io::stdin();
    let Some(_quiet) = Quiet::new() else {
        // No way to turn the echo off: the line is read as typed rather than refused.
        let mut line = String::new();
        stdin.lock().read_line(&mut line)?;
        return Ok(Some(line.trim_end_matches(['\r', '\n']).to_owned()));
    };
    line_of(stdin.lock().bytes())
}

/// The line the keys amount to, read one by one since the terminal no longer edits it: `None` on
/// Ctrl-C, the end of the line at Enter, at Ctrl-D on an empty line or at the end of the input.
fn line_of(keys: impl IntoIterator<Item = io::Result<u8>>) -> io::Result<Option<String>> {
    let mut line: Vec<u8> = Vec::new();
    for key in keys {
        match key? {
            b'\r' | b'\n' => break,
            0x03 => return Ok(None),
            0x04 if line.is_empty() => break,
            0x04 => {}
            // Backspace erases one character, every byte of it.
            0x7f | 0x08 => {
                while let Some(byte) = line.pop() {
                    if byte & 0xc0 != 0x80 {
                        break;
                    }
                }
            }
            // Ctrl-U erases the line.
            0x15 => line.clear(),
            byte => line.push(byte),
        }
    }
    String::from_utf8(line)
        .map(Some)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the secret typed is not UTF-8"))
}

/// The terminal with its echo off and Ctrl-C read as a key rather than sent as a signal: a signal
/// would end the process before it gave the echo back, and leave the terminal mute. The settings it
/// found are given back when it is dropped, on an error or a panic too.
struct Quiet {
    #[cfg(unix)]
    saved: String,
}

impl Quiet {
    #[cfg(unix)]
    fn new() -> Option<Quiet> {
        let saved = Quiet {
            saved: stty(&["-g"])?.trim().to_owned(),
        };
        stty(&["-echo", "-isig", "-icanon", "min", "1", "time", "0"])?;
        Some(saved)
    }

    #[cfg(not(unix))]
    fn new() -> Option<Quiet> {
        None
    }
}

#[cfg(unix)]
impl Drop for Quiet {
    fn drop(&mut self) {
        let _ = stty(&[&self.saved]);
    }
}

/// Runs `stty` on the terminal of the standard input and returns what it printed.
#[cfg(unix)]
fn stty(args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("stty")
        .args(args)
        .stdin(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(keys: &[u8]) -> Option<String> {
        line_of(keys.iter().map(|&b| Ok(b))).expect("line")
    }

    #[test]
    fn reads_the_keys_as_the_terminal_would_edit_them() {
        assert_eq!(typed(b"secret\n").as_deref(), Some("secret"));
        assert_eq!(typed(b"secret\r").as_deref(), Some("secret"));
        assert_eq!(typed(b"secrex\x7ft\nnext").as_deref(), Some("secret"));
        assert_eq!(typed("pré\x7fe".as_bytes()).as_deref(), Some("pre"));
        assert_eq!(typed(b"wrong\x15secret\n").as_deref(), Some("secret"));
        assert_eq!(typed(b"\x7fsec\x04ret").as_deref(), Some("secret"));
        assert_eq!(typed(b"\x04secret").as_deref(), Some(""));
    }

    #[test]
    fn ctrl_c_cancels() {
        assert_eq!(typed(b"secr\x03et\n"), None);
    }
}
