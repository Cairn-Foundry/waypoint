// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The desktop shell: a window over the React front, thin commands into the core, the quick capture
//! window and its global shortcut, and the watch that brings writes of other processes to the screen.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod remote;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use waypoint_api::{BackupInfo, ErrorBody, ErrorCode, ExportResult};
use waypoint_core::{ActorCtx, Error, Workspace};
use waypoint_store_sqlite::{SqliteStore, backup, paths};

const ACTIVITY_EVENT: &str = "waypoint://activity";
const CAPTURE_LABEL: &str = "capture";

struct AppState {
    ws: Workspace,
    ctx: ActorCtx,
    store: Arc<SqliteStore>,
    db_path: PathBuf,
    /// The last activity entry the front was told about.
    seen: AtomicI64,
    shortcut: std::sync::Mutex<Option<Shortcut>>,
}

#[derive(Serialize)]
struct AppInfo {
    version: &'static str,
    db_path: String,
    cli_path: Option<String>,
    backups: Vec<BackupInfo>,
    human_id: String,
    /// `WAYPOINT_PROFILE`: the profile to open at start, as `waypoint mcp --profile` names one.
    start_profile: Option<String>,
}

fn body(error: Error) -> ErrorBody {
    error.body()
}

fn internal(message: impl ToString) -> ErrorBody {
    ErrorBody {
        code: ErrorCode::Internal,
        message: message.to_string(),
        fields: Vec::new(),
        rules: Vec::new(),
    }
}

/// The one door of the front into the core: no rule lives here.
#[tauri::command]
async fn rpc(state: State<'_, Arc<AppState>>, method: String, params: Value) -> Result<Value, ErrorBody> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || waypoint_core::rpc::dispatch(&state.ws, &state.ctx, &method, params))
        .await
        .map_err(internal)?
        .map_err(body)
}

/// The rpc door of a remote profile: the shell holds the token, the page only names the profile.
#[tauri::command]
async fn remote_rpc(profile: String, method: String, params: Value) -> Result<Value, ErrorBody> {
    tauri::async_runtime::spawn_blocking(move || remote::rpc(&profile, &method, &params))
        .await
        .map_err(internal)?
}

#[tauri::command]
async fn list_profiles() -> Result<Vec<remote::ProfileInfo>, ErrorBody> {
    tauri::async_runtime::spawn_blocking(remote::list)
        .await
        .map_err(internal)?
}

#[tauri::command]
async fn add_profile(
    name: String,
    url: String,
    handle: String,
    password: String,
) -> Result<remote::ProfileInfo, ErrorBody> {
    tauri::async_runtime::spawn_blocking(move || remote::add(&name, &url, &handle, &password))
        .await
        .map_err(internal)?
}

#[tauri::command]
async fn remove_profile(name: String) -> Result<(), ErrorBody> {
    tauri::async_runtime::spawn_blocking(move || remote::remove(&name))
        .await
        .map_err(internal)?
}

/// Where the bundled `waypoint` binary sits, for the MCP command the settings show.
fn cli_path() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let name = if cfg!(windows) { "waypoint.exe" } else { "waypoint" };
    let path = exe.parent()?.join(name);
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

/// Links the bundled CLI into a folder of the `PATH`: `/usr/local/bin` when writable, else
/// `~/.local/bin`. The front asks for confirmation first. Returns the link written.
#[tauri::command]
fn install_cli() -> Result<String, ErrorBody> {
    let source = cli_path().ok_or_else(|| internal("the waypoint command is not bundled with this build"))?;
    #[cfg(unix)]
    {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let candidates = [
            Some(PathBuf::from("/usr/local/bin")),
            home.map(|h| h.join(".local/bin")),
        ];
        for dir in candidates.into_iter().flatten() {
            if std::fs::create_dir_all(&dir).is_err() {
                continue;
            }
            let link = dir.join("waypoint");
            if link.symlink_metadata().is_ok() {
                // Only a link we would have written is replaced; a real file there is someone else's.
                if !link
                    .symlink_metadata()
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false)
                {
                    continue;
                }
                if std::fs::remove_file(&link).is_err() {
                    continue;
                }
            }
            if std::os::unix::fs::symlink(&source, &link).is_ok() {
                return Ok(link.to_string_lossy().into_owned());
            }
        }
        Err(internal(format!(
            "no writable folder of the PATH: link {source} yourself"
        )))
    }
    #[cfg(not(unix))]
    {
        Err(internal(format!("add the folder of {source} to your PATH")))
    }
}

#[tauri::command]
fn app_info(state: State<'_, Arc<AppState>>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        db_path: state.db_path.to_string_lossy().into_owned(),
        cli_path: cli_path(),
        backups: backup::list(&backup::backup_dir(&state.db_path)),
        human_id: state.ctx.actor_id.clone(),
        start_profile: std::env::var("WAYPOINT_PROFILE").ok().filter(|name| !name.is_empty()),
    }
}

#[tauri::command]
async fn backup_now(state: State<'_, Arc<AppState>>) -> Result<BackupInfo, ErrorBody> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let stamp = chrono::Utc::now().format("%Y-%m-%dT%H-%M-%S").to_string();
        backup::create(&state.store, &backup::backup_dir(&state.db_path), &stamp)
    })
    .await
    .map_err(internal)?
    .map_err(body)
}

#[tauri::command]
async fn export_markdown(
    state: State<'_, Arc<AppState>>,
    directory: String,
    project: Option<String>,
    include_archived: bool,
) -> Result<ExportResult, ErrorBody> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let options = waypoint_export::ExportOptions {
            project,
            include_archived,
        };
        waypoint_export::export(&state.ws, std::path::Path::new(&directory), &options)
    })
    .await
    .map_err(internal)?
    .map_err(body)
}

/// Writes the portable configuration to a file the person chose.
#[tauri::command]
async fn save_config(state: State<'_, Arc<AppState>>, path: String) -> Result<(), ErrorBody> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let file = state.ws.export_config().map_err(body)?;
        let text = serde_json::to_string_pretty(&file).map_err(internal)?;
        std::fs::write(&path, text + "\n").map_err(internal)
    })
    .await
    .map_err(internal)?
}

/// Reads a `waypoint.config.json` the person chose and merges it.
#[tauri::command]
async fn load_config(state: State<'_, Arc<AppState>>, path: String) -> Result<Value, ErrorBody> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let meta = std::fs::metadata(&path).map_err(internal)?;
        if meta.len() > 5 * 1024 * 1024 {
            return Err(internal("this file is too large for a configuration"));
        }
        let text = std::fs::read_to_string(&path).map_err(internal)?;
        let params: Value = serde_json::from_str(&text).map_err(|e| ErrorBody {
            code: ErrorCode::ValidationFailed,
            message: format!("not a valid configuration file: {e}"),
            fields: Vec::new(),
            rules: Vec::new(),
        })?;
        waypoint_core::rpc::dispatch(&state.ws, &state.ctx, "import_config", params).map_err(body)
    })
    .await
    .map_err(internal)?
}

/// Checks the workspace now: called when the window gets the focus back.
#[tauri::command]
fn sync_now(app: AppHandle, state: State<'_, Arc<AppState>>) {
    publish_changes(&app, &state);
}

#[tauri::command]
fn show_capture(app: AppHandle) {
    let is_visible = app
        .get_webview_window(CAPTURE_LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    if !is_visible {
        toggle_capture(&app);
    }
}

#[tauri::command]
fn hide_capture(app: AppHandle) {
    if let Some(window) = app.get_webview_window(CAPTURE_LABEL) {
        let _ = window.hide();
    }
}

/// Registers the global capture shortcut, replacing the previous one.
#[tauri::command]
fn set_capture_shortcut(app: AppHandle, state: State<'_, Arc<AppState>>, accelerator: String) -> Result<(), ErrorBody> {
    register_shortcut(&app, &state, &accelerator).map_err(internal)
}

fn register_shortcut(app: &AppHandle, state: &AppState, accelerator: &str) -> Result<(), String> {
    let shortcut: Shortcut = accelerator
        .parse()
        .map_err(|e| format!("invalid shortcut `{accelerator}`: {e}"))?;
    let mut current = state.shortcut.lock().map_err(|_| "poisoned".to_owned())?;
    if let Some(previous) = current.take() {
        let _ = app.global_shortcut().unregister(previous);
    }
    app.global_shortcut().register(shortcut).map_err(|e| e.to_string())?;
    *current = Some(shortcut);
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

/// Sends the front the activity written since it last heard, by this process or any other.
fn publish_changes(app: &AppHandle, state: &AppState) {
    let seen = state.seen.load(Ordering::SeqCst);
    let Ok(events) = state.ws.activity_since(seen, 2000) else {
        return;
    };
    if let Some(last) = events.last() {
        state.seen.store(last.id, Ordering::SeqCst);
        let _ = app.emit(ACTIVITY_EVENT, &events);
    }
}

/// Polls `PRAGMA data_version` every second: it moves on every commit of another connection.
fn watch(app: AppHandle, state: Arc<AppState>) {
    std::thread::spawn(move || {
        let mut version = state.ws.data_version().unwrap_or(0);
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let Ok(next) = state.ws.data_version() else {
                continue;
            };
            if next != version {
                version = next;
                publish_changes(&app, &state);
            }
        }
    });
}

/// The language of the system: an application started from the Finder or a menu has no `LANG`.
fn language() -> String {
    sys_locale::get_locale()
        .or_else(|| std::env::var("LANG").ok())
        .unwrap_or_default()
        .to_lowercase()
}

fn human_name() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default()
}

fn open_state() -> Result<AppState, String> {
    let db_path = paths::database_path().ok_or("cannot find the data folder of the application")?;
    let store = Arc::new(SqliteStore::open(&db_path).map_err(|e| e.to_string())?);
    let ws = Workspace::new(store.clone());
    ws.initialize(&language(), &human_name()).map_err(|e| e.to_string())?;
    let ctx = ws.human_ctx().map_err(|e| e.to_string())?;
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    // A failed backup must not keep the application closed: it is retried on the next launch.
    let _ = backup::daily(&store, &backup::backup_dir(&db_path), &today);
    let seen = AtomicI64::new(ws.last_activity_id().unwrap_or(0));
    Ok(AppState {
        ws,
        ctx,
        store,
        db_path,
        seen,
        shortcut: std::sync::Mutex::new(None),
    })
}

fn main() {
    let state = match open_state() {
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
                .with_denylist(&[CAPTURE_LABEL])
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        toggle_capture(app);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state.clone())
        .setup(move |app| {
            let capture = WebviewWindowBuilder::new(app, CAPTURE_LABEL, WebviewUrl::App("index.html#/capture".into()))
                .title("Waypoint capture")
                .inner_size(600.0, 168.0)
                .resizable(false)
                .decorations(false)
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
            if let Err(error) = register_shortcut(app.handle(), &state, &accelerator) {
                eprintln!("waypoint: the capture shortcut is not available: {error}");
            }
            watch(app.handle().clone(), state.clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            rpc,
            app_info,
            install_cli,
            backup_now,
            export_markdown,
            save_config,
            load_config,
            sync_now,
            show_capture,
            hide_capture,
            set_capture_shortcut,
            remote_rpc,
            list_profiles,
            add_profile,
            remove_profile
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|error| {
            eprintln!("waypoint: {error}");
            std::process::exit(1);
        });
}
