// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The self-hostable server: the same core behind an authenticated HTTP API, a WebSocket of the
//! activity, the MCP endpoint over HTTP and the web build of the front.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::StatusCode;
use axum::routing::{any, delete, get, post};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::timeout::TimeoutLayer;
use waypoint_core::Workspace;

pub mod auth;
mod error;
mod extract;
mod limiter;
mod routes;

use auth::AuthStore;
pub use error::ApiError;
pub use extract::Authed;
use limiter::{Limiter, PasswordGate};
use routes::{doors, events, session, tokens, web};

pub const SESSION_COOKIE: &str = "waypoint_session";
pub const CSRF_HEADER: &str = "x-waypoint-request";
/// Sent as `token` by a client that signs in to keep the session itself, as a bearer token.
pub const SESSION_TOKEN_HEADER: &str = "x-waypoint-session";
const BODY_LIMIT: usize = 2 * 1024 * 1024;
/// A request, its body included, is answered within this time: a client that sends its body a byte
/// at a time, which the TLS proxy streams through, does not hold a connection for ever. The event
/// stream is not bound by it: its upgrade answers at once.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

pub struct Config {
    /// The `vite build` output of the front; `None` serves a page that says how to build it.
    pub web_dir: Option<PathBuf>,
    /// The address people reach the server at, e.g. `https://waypoint.example.com`.
    pub public_url: Option<String>,
}

impl Config {
    pub(crate) fn is_secure(&self) -> bool {
        self.public_url
            .as_deref()
            .is_some_and(|url| url.starts_with("https://"))
    }
}

pub struct AppState {
    pub ws: Workspace,
    pub auth: Arc<AuthStore>,
    pub config: Config,
    pub(crate) limiter: Limiter,
    pub(crate) password_gate: PasswordGate,
}

impl AppState {
    pub fn new(ws: Workspace, auth: Arc<AuthStore>, config: Config) -> Arc<Self> {
        Arc::new(AppState {
            ws,
            auth,
            config,
            limiter: Limiter::default(),
            password_gate: PasswordGate::for_this_machine(),
        })
    }
}

pub fn router(state: Arc<AppState>) -> Router {
    let api = Router::new()
        .route("/api/health", get(session::health))
        .route(
            "/api/auth/login",
            post(session::login).layer(DefaultBodyLimit::max(session::LOGIN_BODY_LIMIT)),
        )
        .route("/api/auth/logout", post(session::logout))
        .route("/api/auth/me", get(session::me))
        .route("/api/tokens", get(tokens::list_tokens).post(tokens::create_token))
        .route("/api/tokens/{id}", delete(tokens::revoke_token))
        .route("/api/rpc/{method}", post(doors::rpc))
        .route("/api/events", get(events::events))
        .route("/api/{*rest}", any(web::api_not_found))
        .route("/mcp", post(doors::mcp));
    let front = match state
        .config
        .web_dir
        .as_ref()
        .filter(|dir| dir.join("index.html").is_file())
    {
        Some(dir) => {
            Router::new().fallback_service(ServeDir::new(dir).not_found_service(ServeFile::new(dir.join("index.html"))))
        }
        None => Router::new().fallback(web::missing_front),
    };
    api.merge(front)
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .layer(axum::middleware::from_fn(error::json_errors))
        .layer(axum::middleware::from_fn(web::security_headers))
        .with_state(state)
}
