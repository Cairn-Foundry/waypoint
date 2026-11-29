// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The watch that brings to the screen what other processes (an MCP client, the CLI) write.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{AppHandle, Emitter, State};
use waypoint_api::ErrorBody;

use crate::error::blocking;
use crate::state::AppState;

const ACTIVITY_EVENT: &str = "waypoint://activity";

/// Sends the front the activity written since it last heard, by this process or any other. False when the
/// read failed: those changes are still to tell.
fn publish_changes(app: &AppHandle, state: &AppState) -> bool {
    let seen = state.seen.load(Ordering::SeqCst);
    let Ok(events) = state.ws.activity_since(seen, 2000) else {
        return false;
    };
    if let Some(last) = events.last() {
        state.seen.store(last.id, Ordering::SeqCst);
        let _ = app.emit(ACTIVITY_EVENT, &events);
    }
    true
}

/// Polls `PRAGMA data_version` every second: it moves on every commit of another connection.
pub fn start(app: AppHandle, state: Arc<AppState>) {
    std::thread::spawn(move || {
        let mut version = state.ws.data_version().unwrap_or(0);
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let Ok(next) = state.ws.data_version() else {
                continue;
            };
            // A failed read leaves the version behind, so the next tick tries again.
            if next != version && publish_changes(&app, &state) {
                version = next;
            }
        }
    });
}

/// Checks the workspace now: called when the window gets the focus back, off the main thread so a busy
/// database never freezes the window.
#[tauri::command]
pub async fn sync_now(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), ErrorBody> {
    let state = state.inner().clone();
    blocking(move || {
        publish_changes(&app, &state);
        Ok(())
    })
    .await
}
