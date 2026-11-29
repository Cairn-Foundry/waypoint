// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The quick capture window and the global shortcut that shows it from any application.

use std::sync::Arc;

use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use waypoint_api::ErrorBody;

use crate::error::internal;
use crate::state::AppState;

pub const CAPTURE_LABEL: &str = "capture";

/// The global shortcut plugin: any registered shortcut toggles the capture window.
pub fn shortcut_plugin() -> TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                toggle_capture(app);
            }
        })
        .build()
}

/// The size of the capture card, its natural height included: the window is the card, edge to edge.
const CAPTURE_SIZE: (f64, f64) = (600.0, 140.0);

/// Builds the hidden capture window, which hides again as soon as it loses the focus, and registers
/// the shortcut of the settings.
pub fn setup(app: &AppHandle, state: &AppState) -> tauri::Result<()> {
    // The window is exactly the card, and the system draws its shadow. A transparent window around a
    // floating card would need the private API of macOS (`macOSPrivateApi`), which a store build
    // refuses and an update of the system may break, and a compositor on Linux: an opaque window has
    // neither cost, and Windows 11 rounds its corners.
    let capture = WebviewWindowBuilder::new(app, CAPTURE_LABEL, WebviewUrl::App("index.html#/capture".into()))
        .title("Waypoint capture")
        .inner_size(CAPTURE_SIZE.0, CAPTURE_SIZE.1)
        .resizable(false)
        .decorations(false)
        .shadow(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .center()
        .build()?;
    let hidden = capture.clone();
    capture.on_window_event(move |event| {
        if let WindowEvent::Focused(false) = event {
            let _ = hidden.hide();
        }
    });
    let accelerator = state
        .ws
        .configuration()
        .map(|c| c.settings.capture_shortcut)
        .unwrap_or_default();
    if let Err(error) = register_shortcut(app, state, &accelerator) {
        eprintln!("waypoint: the capture shortcut is not available: {error}");
    }
    Ok(())
}

#[tauri::command]
pub fn show_capture(app: AppHandle) {
    let is_visible = app
        .get_webview_window(CAPTURE_LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    if !is_visible {
        toggle_capture(&app);
    }
}

#[tauri::command]
pub fn hide_capture(app: AppHandle) {
    if let Some(window) = app.get_webview_window(CAPTURE_LABEL) {
        let _ = window.hide();
    }
}

/// Registers the global capture shortcut, replacing the previous one.
#[tauri::command]
pub fn set_capture_shortcut(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    accelerator: String,
) -> Result<(), ErrorBody> {
    register_shortcut(&app, &state, &accelerator).map_err(internal)
}

fn register_shortcut(app: &AppHandle, state: &AppState, accelerator: &str) -> Result<(), String> {
    let shortcut: Shortcut = accelerator
        .parse()
        .map_err(|e| format!("invalid shortcut `{accelerator}`: {e}"))?;
    let mut current = state.shortcut.lock().map_err(|_| "poisoned".to_owned())?;
    if *current == Some(shortcut) {
        return Ok(());
    }
    // The new one first: a shortcut another application holds is refused, and the previous one
    // must then still open the capture.
    app.global_shortcut().register(shortcut).map_err(|e| e.to_string())?;
    if let Some(previous) = current.replace(shortcut) {
        let _ = app.global_shortcut().unregister(previous);
    }
    Ok(())
}

fn toggle_capture(app: &AppHandle) {
    let Some(window) = app.get_webview_window(CAPTURE_LABEL) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
    } else {
        let _ = window.center();
        let _ = window.show();
        let _ = window.set_focus();
        let _ = window.emit("waypoint://capture-open", ());
    }
}
