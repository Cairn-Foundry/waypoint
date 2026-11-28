// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The desktop shell: a window over the React front, thin commands into the core, the quick capture
//! window and its global shortcut, and the watch that brings writes of other processes to the screen.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod capture;
mod cli;
mod error;
mod remote;
mod state;
mod watch;
mod workspace;

use std::sync::Arc;

use tauri::Manager;

fn main() {
    let state = match state::open() {
        Ok(state) => Arc::new(state),
        Err(error) => {
            eprintln!("waypoint: {error}");
            std::process::exit(1);
        }
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_denylist(&[capture::CAPTURE_LABEL])
                .build(),
        )
        .plugin(capture::shortcut_plugin())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state.clone())
        .setup(move |app| {
            capture::setup(app.handle(), &state)?;
            watch::start(app.handle().clone(), state.clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            workspace::rpc,
            workspace::app_info,
            cli::install_cli,
            workspace::backup_now,
            workspace::export_markdown,
            workspace::save_config,
            workspace::load_config,
            watch::sync_now,
            capture::show_capture,
            capture::hide_capture,
            capture::set_capture_shortcut,
            remote::remote_rpc,
            remote::list_profiles,
            remote::add_profile,
            remote::remove_profile
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|error| {
            eprintln!("waypoint: {error}");
            std::process::exit(1);
        });
}

#[cfg(test)]
mod tests {
    /// The opener opens a link only within its scope: unscoped, it opens none; too wide, a page
    /// could hand the system any `file:` or custom scheme. Exactly http, https and mailto.
    #[test]
    fn links_open_only_for_http_https_and_mailto() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).expect("capability");
        let permissions = capability["permissions"].as_array().expect("permissions");
        let opener: Vec<&serde_json::Value> = permissions
            .iter()
            .filter(|p| {
                p.as_str()
                    .or_else(|| p["identifier"].as_str())
                    .is_some_and(|id| id.starts_with("opener:"))
            })
            .collect();
        assert_eq!(opener.len(), 1, "one opener permission: {opener:?}");
        assert_eq!(opener[0]["identifier"], "opener:allow-open-url");
        let mut urls: Vec<&str> = opener[0]["allow"]
            .as_array()
            .expect("a scoped permission")
            .iter()
            .filter_map(|entry| entry["url"].as_str())
            .collect();
        urls.sort_unstable();
        assert_eq!(urls, ["http://*", "https://*", "mailto:*"]);
    }
}
