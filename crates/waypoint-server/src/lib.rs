// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The self-hostable server: the same core behind an authenticated HTTP API, a WebSocket of the
//! activity, the MCP endpoint over HTTP and the web build of the front.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, Query, State};
use axum::http::header::{self, HeaderMap, HeaderValue};
use axum::http::request::Parts;
use axum::http::{Method, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use tower_http::services::{ServeDir, ServeFile};
use waypoint_api::{ActorKind, ErrorBody, ErrorCode};
use waypoint_core::{ActorCtx, Workspace};

pub mod auth;

use auth::{AuthStore, Credential, User};

pub const SESSION_COOKIE: &str = "waypoint_session";
pub const CSRF_HEADER: &str = "x-waypoint-request";
const BODY_LIMIT: usize = 2 * 1024 * 1024;
const EVENTS_EVERY: Duration = Duration::from_secs(1);
const FRONT_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
font-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

pub struct Config {
    /// The `vite build` output of the front; `None` serves a page that says how to build it.
    pub web_dir: Option<PathBuf>,
    /// The address people reach the server at, e.g. `https://waypoint.example.com`.
    pub public_url: Option<String>,
}

impl Config {
    fn is_secure(&self) -> bool {
        self.public_url
            .as_deref()
            .is_some_and(|url| url.starts_with("https://"))
    }
}

pub struct AppState {
    pub ws: Workspace,
    pub auth: Arc<AuthStore>,
    pub config: Config,
    limiter: Limiter,
}

impl AppState {
    pub fn new(ws: Workspace, auth: Arc<AuthStore>, config: Config) -> Arc<Self> {
        Arc::new(AppState {
            ws,
            auth,
            config,
            limiter: Limiter::default(),
        })
    }
}

/// Exponential backoff on failed logins, per client address and per handle.
#[derive(Default)]
struct Limiter {
    failures: Mutex<HashMap<String, (u32, Instant)>>,
}

const FREE_ATTEMPTS: u32 = 5;
const MAX_LOCK_SECS: u64 = 900;

impl Limiter {
    /// Seconds to wait before another attempt, if any key is locked.
    fn locked_for(&self, keys: &[String]) -> Option<u64> {
        let failures = self.failures.lock().ok()?;
        let now = Instant::now();
        keys.iter()
            .filter_map(|key| failures.get(key))
            .filter(|(_, until)| *until > now)
            .map(|(_, until)| (*until - now).as_secs().max(1))
            .max()
    }

    fn fail(&self, keys: &[String]) {
        let Ok(mut failures) = self.failures.lock() else { return };
        let now = Instant::now();
        for key in keys {
            let entry = failures.entry(key.clone()).or_insert((0, now));
            entry.0 += 1;
            if entry.0 >= FREE_ATTEMPTS {
                let secs = 2u64.saturating_pow(entry.0 - FREE_ATTEMPTS).min(MAX_LOCK_SECS);
                entry.1 = now + Duration::from_secs(secs);
            }
        }
        // Old entries go, so a scan of handles cannot grow the map without end.
        if failures.len() > 10_000 {
            failures.retain(|_, (_, until)| *until > now);
        }
    }

    fn succeed(&self, keys: &[String]) {
        if let Ok(mut failures) = self.failures.lock() {
            for key in keys {
                failures.remove(key);
            }
        }
    }
}

/// A refused request: the status and the body of the core, whatever failed.
pub struct ApiError(StatusCode, ErrorBody);

impl ApiError {
    fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        let body = ErrorBody {
            code,
            message: message.into(),
            fields: Vec::new(),
            rules: Vec::new(),
        };
        ApiError(status_of(code), body)
    }

    fn internal(error: impl std::fmt::Display) -> Self {
        eprintln!("waypoint-server: internal error: {error}");
        ApiError::new(ErrorCode::Internal, "internal error")
    }
}

fn status_of(code: ErrorCode) -> StatusCode {
    match code {
        ErrorCode::NotFound => StatusCode::NOT_FOUND,
        ErrorCode::ValidationFailed | ErrorCode::DorNotMet => StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Conflict | ErrorCode::AlreadyClaimed | ErrorCode::NotReady | ErrorCode::Blocked => {
            StatusCode::CONFLICT
        }
        ErrorCode::Unauthorized => StatusCode::UNAUTHORIZED,
        ErrorCode::Forbidden => StatusCode::FORBIDDEN,
        ErrorCode::Internal => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

impl From<waypoint_core::Error> for ApiError {
    fn from(error: waypoint_core::Error) -> Self {
        let body = error.body();
        if body.code == ErrorCode::Internal {
            return ApiError::internal(error);
        }
        ApiError(status_of(body.code), body)
    }
}

impl From<auth::AuthError> for ApiError {
    fn from(error: auth::AuthError) -> Self {
        ApiError::internal(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(self.1)).into_response()
    }
}

type ApiResult<T> = Result<T, ApiError>;

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> ApiResult<T> {
    tokio::task::spawn_blocking(work).await.map_err(ApiError::internal)
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_owned())
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(|token| token.trim().to_owned())
}

/// A browser cannot set headers on a WebSocket: its token rides in the protocol list, `bearer.<token>`.
fn protocol_bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::SEC_WEBSOCKET_PROTOCOL)?
        .to_str()
        .ok()?
        .split(',')
        .find_map(|p| p.trim().strip_prefix("bearer.").map(str::to_owned))
}

/// The origin of a browser request is the server itself: its public address or the host it was asked for.
fn is_same_origin(state: &AppState, headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok()) else {
        return true;
    };
    if let Some(public) = &state.config.public_url
        && origin.trim_end_matches('/') == public.trim_end_matches('/')
    {
        return true;
    }
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    host.is_some_and(|host| origin.split_once("://").is_some_and(|(_, rest)| rest == host))
}

/// The person behind a request, from its bearer token or its session cookie.
pub struct Authed {
    pub user: User,
    pub ctx: ActorCtx,
    pub credential: Credential,
    pub is_cookie: bool,
    pub secret: String,
}

impl FromRequestParts<Arc<AppState>> for Authed {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Arc<AppState>) -> ApiResult<Self> {
        let (secret, is_cookie) = match bearer(&parts.headers).or_else(|| protocol_bearer(&parts.headers)) {
            Some(token) => (token, false),
            None => match cookie_value(&parts.headers, SESSION_COOKIE) {
                Some(cookie) => (cookie, true),
                None => return Err(ApiError::new(ErrorCode::Unauthorized, "sign in first")),
            },
        };
        // A cookie rides along on any request a browser sends: a write must prove it comes from our page.
        if is_cookie {
            let is_read = parts.method == Method::GET || parts.method == Method::HEAD;
            let has_header = parts.headers.get(CSRF_HEADER).is_some_and(|v| v == "1");
            if (!is_read && !has_header) || !is_same_origin(state, &parts.headers) {
                return Err(ApiError::new(ErrorCode::Forbidden, "cross-site request refused"));
            }
        }
        let auth = state.auth.clone();
        let lookup = secret.clone();
        let found = blocking(move || auth.resolve(&lookup)).await??;
        let Some((user, credential)) = found else {
            return Err(ApiError::new(
                ErrorCode::Unauthorized,
                "this session or token is not valid",
            ));
        };
        let ctx = ActorCtx {
            actor_id: user.actor_id.clone(),
            kind: ActorKind::Human,
        };
        Ok(Authed {
            user,
            ctx,
            credential,
            is_cookie,
            secret,
        })
    }
}

impl Authed {
    /// A personal access token is what an agent holds: it opens /mcp, where nothing is deleted and the
    /// configuration is read only. The rpc door and the tokens themselves need a signed-in session.
    fn require_session(&self) -> ApiResult<()> {
        if matches!(self.credential, Credential::Token { .. }) {
            return Err(ApiError::new(
                ErrorCode::Forbidden,
                "a personal access token opens /mcp only: sign in for the full API",
            ));
        }
        Ok(())
    }
}

/// The client address, when the server runs behind a real listener (tests have none).
struct ClientIp(String);

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let ip = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0.ip().to_string());
        Ok(ClientIp(ip.unwrap_or_else(|| "local".into())))
    }
}

#[derive(Deserialize)]
struct Login {
    handle: String,
    password: String,
}

/// The request reached the server over TLS: a public `https://` address, or a proxy that says so.
fn is_https(state: &AppState, headers: &HeaderMap) -> bool {
    state.config.is_secure()
        || headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|proto| {
                proto
                    .split(',')
                    .next()
                    .is_some_and(|first| first.trim().eq_ignore_ascii_case("https"))
            })
}

fn session_cookie(secure: bool, value: &str, max_age: i64) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    let cookie = format!("{SESSION_COOKIE}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}");
    HeaderValue::from_str(&cookie).unwrap_or_else(|_| HeaderValue::from_static(""))
}

fn actor_json(state: &AppState, user: &User) -> Value {
    let actor = state
        .ws
        .actors()
        .ok()
        .and_then(|actors| actors.into_iter().find(|a| a.id == user.actor_id));
    json!({ "actor": actor, "handle": user.handle, "is_admin": user.is_admin })
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

async fn login(
    State(state): State<Arc<AppState>>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(input): Json<Login>,
) -> ApiResult<Response> {
    let handle = input.handle.trim().to_lowercase();
    // Keyed on the handle, never on the address alone: behind the TLS proxy every person shares one
    // address, and a lock on it would shut every member out.
    let keys = vec![format!("handle:{handle}"), format!("pair:{ip}:{handle}")];
    if let Some(wait) = state.limiter.locked_for(&keys) {
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, wait.to_string())],
            Json(ErrorBody {
                code: ErrorCode::Unauthorized,
                message: format!("too many failed attempts, retry in {wait} s"),
                fields: Vec::new(),
                rules: Vec::new(),
            }),
        )
            .into_response());
    }
    let auth = state.auth.clone();
    let user = blocking(move || auth.verify(&handle, &input.password)).await??;
    let Some(user) = user else {
        state.limiter.fail(&keys);
        return Err(ApiError::new(ErrorCode::Unauthorized, "wrong handle or password"));
    };
    state.limiter.succeed(&keys);
    let auth = state.auth.clone();
    let actor_id = user.actor_id.clone();
    let token = blocking(move || auth.create_session(&actor_id)).await??;
    let mut body = actor_json(&state, &user);
    body["token"] = json!(token);
    let cookie = session_cookie(is_https(&state, &headers), &token, 30 * 24 * 3600);
    Ok(([(header::SET_COOKIE, cookie)], Json(body)).into_response())
}

async fn logout(State(state): State<Arc<AppState>>, headers: HeaderMap, authed: Authed) -> ApiResult<Response> {
    if authed.credential == Credential::Session {
        let auth = state.auth.clone();
        blocking(move || auth.delete_session(&authed.secret)).await??;
    }
    Ok((
        [(header::SET_COOKIE, session_cookie(is_https(&state, &headers), "", 0))],
        StatusCode::NO_CONTENT,
    )
        .into_response())
}

async fn me(State(state): State<Arc<AppState>>, authed: Authed) -> Json<Value> {
    Json(actor_json(&state, &authed.user))
}

async fn list_tokens(State(state): State<Arc<AppState>>, authed: Authed) -> ApiResult<Json<Value>> {
    authed.require_session()?;
    let auth = state.auth.clone();
    let tokens = blocking(move || auth.tokens(&authed.user.actor_id)).await??;
    Ok(Json(json!(tokens)))
}

#[derive(Deserialize)]
struct NewToken {
    name: String,
}

async fn create_token(
    State(state): State<Arc<AppState>>,
    authed: Authed,
    Json(input): Json<NewToken>,
) -> ApiResult<Response> {
    authed.require_session()?;
    let auth = state.auth.clone();
    let created = blocking(move || auth.create_token(&authed.user.actor_id, &input.name)).await?;
    match created {
        Ok((info, secret)) => {
            let mut body = json!(info);
            body["token"] = json!(secret);
            Ok((StatusCode::CREATED, Json(body)).into_response())
        }
        Err(error) => Err(ApiError::new(ErrorCode::ValidationFailed, error.0)),
    }
}

async fn revoke_token(
    State(state): State<Arc<AppState>>,
    authed: Authed,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    authed.require_session()?;
    let auth = state.auth.clone();
    if blocking(move || auth.revoke_token(&authed.user.actor_id, &id)).await?? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::new(ErrorCode::NotFound, "no such token"))
    }
}

/// The door of the front: the same dispatch as the desktop shell, as the signed-in person.
async fn rpc(
    State(state): State<Arc<AppState>>,
    authed: Authed,
    Path(method): Path<String>,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    authed.require_session()?;
    if !authed.user.is_admin && waypoint_core::rpc::ADMIN_METHODS.contains(&method.as_str()) {
        return Err(ApiError::new(
            ErrorCode::Forbidden,
            "only an administrator of this server changes the configuration, the names or the trash",
        ));
    }
    let params: Value = if body.iter().all(u8::is_ascii_whitespace) {
        Value::Null
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| ApiError::new(ErrorCode::ValidationFailed, format!("invalid JSON: {e}")))?
    };
    let ws = state.ws.clone();
    let result = blocking(move || waypoint_core::rpc::dispatch(&ws, &authed.ctx, &method, params)).await?;
    Ok(Json(result?))
}

/// MCP over HTTP: one JSON-RPC message (or batch) per request, answered as JSON, as the token's person.
async fn mcp(State(state): State<Arc<AppState>>, authed: Authed, body: Bytes) -> ApiResult<Response> {
    let message: Value = match serde_json::from_slice(&body) {
        Ok(message) => message,
        Err(error) => {
            let answer = json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": format!("parse error: {error}") } });
            return Ok(Json(answer).into_response());
        }
    };
    let ws = state.ws.clone();
    let answer = blocking(move || waypoint_mcp::Server::for_actor(ws, authed.ctx).handle(message)).await?;
    Ok(match answer {
        Some(answer) => Json(answer).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    })
}

#[derive(Deserialize)]
struct EventsQuery {
    after: Option<i64>,
}

async fn events(
    State(state): State<Arc<AppState>>,
    authed: Authed,
    Query(query): Query<EventsQuery>,
    upgrade: WebSocketUpgrade,
) -> ApiResult<Response> {
    let ws = state.ws.clone();
    let after = match query.after {
        Some(after) => after,
        None => blocking(move || ws.last_activity_id()).await??,
    };
    Ok(upgrade
        .protocols(["waypoint"])
        .on_upgrade(move |socket| stream_events(state, authed, socket, after)))
}

/// Sends every new activity batch; checks once a second, and drops the stream if the access ends.
async fn stream_events(state: Arc<AppState>, authed: Authed, mut socket: WebSocket, mut after: i64) {
    let mut ticks = tokio::time::interval(EVENTS_EVERY);
    let mut count: u32 = 0;
    loop {
        tokio::select! {
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                Some(Ok(_)) => {}
            },
            _ = ticks.tick() => {
                count = count.wrapping_add(1);
                if count.is_multiple_of(10) {
                    let auth = state.auth.clone();
                    let secret = authed.secret.clone();
                    if !matches!(blocking(move || auth.resolve(&secret)).await, Ok(Ok(Some(_)))) {
                        let _ = socket.send(Message::Close(None)).await;
                        return;
                    }
                }
                let ws = state.ws.clone();
                let Ok(Ok(batch)) = blocking(move || ws.activity_since(after, 500)).await else { continue };
                if let Some(last) = batch.last() {
                    after = last.id;
                    let Ok(text) = serde_json::to_string(&batch) else { continue };
                    if socket.send(Message::Text(text.into())).await.is_err() {
                        return;
                    }
                }
            }
        }
    }
}

async fn missing_front() -> Html<&'static str> {
    Html(
        "<!doctype html><meta charset=\"utf-8\"><title>Waypoint</title>\
         <p>The web front is not built. Build it with <code>pnpm install &amp;&amp; pnpm --filter @waypoint/desktop web:build</code>, \
         then start the server with <code>--web apps/desktop/dist</code>.</p>",
    )
}

async fn api_not_found() -> ApiError {
    ApiError::new(ErrorCode::NotFound, "no such endpoint")
}

/// Security headers on every answer; the strict policy fits the front as it is built.
async fn security_headers(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(FRONT_CSP));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert("cross-origin-opener-policy", HeaderValue::from_static("same-origin"));
    response
}

pub fn router(state: Arc<AppState>) -> Router {
    let api = Router::new()
        .route("/api/health", get(health))
        .route("/api/auth/login", post(login))
        .route("/api/auth/logout", post(logout))
        .route("/api/auth/me", get(me))
        .route("/api/tokens", get(list_tokens).post(create_token))
        .route("/api/tokens/{id}", delete(revoke_token))
        .route("/api/rpc/{method}", post(rpc))
        .route("/api/events", get(events))
        .route("/api/{*rest}", axum::routing::any(api_not_found))
        .route("/mcp", post(mcp));
    let front = match state
        .config
        .web_dir
        .as_ref()
        .filter(|dir| dir.join("index.html").is_file())
    {
        Some(dir) => {
            Router::new().fallback_service(ServeDir::new(dir).not_found_service(ServeFile::new(dir.join("index.html"))))
        }
        None => Router::new().fallback(missing_front),
    };
    api.merge(front)
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(axum::middleware::from_fn(security_headers))
        .with_state(state)
}
