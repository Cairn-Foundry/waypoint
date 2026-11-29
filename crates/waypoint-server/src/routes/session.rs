// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Signing in and out, the person behind a session, and the health check.

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::{self, HeaderMap, HeaderValue};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use waypoint_api::{ErrorBody, ErrorCode};

use crate::auth::{Credential, User};
use crate::error::{ApiError, ApiResult, blocking};
use crate::extract::{ApiJson, Authed, ClientIp};
use crate::{AppState, SESSION_COOKIE, SESSION_TOKEN_HEADER};

/// The longest handle the core gives a member.
const HANDLE_MAX: usize = 40;
/// A handle of 40 bytes and a password of 1024 fit many times over: the 2 MiB of the rpc door would
/// only let an anonymous client make the server parse and hash megabytes.
pub(crate) const LOGIN_BODY_LIMIT: usize = 4 * 1024;

#[derive(Deserialize)]
pub(crate) struct Login {
    handle: String,
    password: String,
}

/// The request reached the server over TLS: a public `https://` address, or a proxy that says so.
pub(crate) fn is_https(state: &AppState, headers: &HeaderMap) -> bool {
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

/// The member as the front shows them. The actors are read off the async workers, as every SQLite
/// read is, and a failed read is an error: a `null` actor would show a signed-in person as nobody.
async fn actor_json(state: &AppState, user: &User) -> ApiResult<Value> {
    let ws = state.ws.clone();
    let actor_id = user.actor_id.clone();
    let actor = blocking(move || ws.actors())
        .await??
        .into_iter()
        .find(|a| a.id == actor_id);
    Ok(json!({ "actor": actor, "handle": user.handle, "is_admin": user.is_admin }))
}

pub(crate) async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

pub(crate) async fn login(
    State(state): State<Arc<AppState>>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    ApiJson(input): ApiJson<Login>,
) -> ApiResult<Response> {
    let handle = input.handle.trim().to_lowercase();
    // No member has a longer handle (the core refuses one): a longer one is refused before it costs a
    // password check or a place in the limiter.
    if handle.len() > HANDLE_MAX {
        return Err(ApiError::new(
            ErrorCode::ValidationFailed,
            format!("a handle has {HANDLE_MAX} characters at most"),
        ));
    }
    // Keyed on the handle, never on the address alone: behind the TLS proxy every person shares one
    // address, and a lock on it would shut every member out.
    let keys = vec![format!("handle:{handle}"), format!("pair:{ip}:{handle}")];
    if let Some(wait) = state.limiter.locked_for(&keys) {
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, wait.to_string())],
            Json(ErrorBody::new(
                ErrorCode::Unauthorized,
                format!("too many failed attempts, retry in {wait} s"),
            )),
        )
            .into_response());
    }
    // The failure is counted where the check ends, not after the await: a client that hangs up as
    // soon as its guess is sent would otherwise guess without ever being counted.
    let checked = state.clone();
    let user = state
        .password_gate
        .run(move || {
            let user = checked.auth.verify(&handle, &input.password);
            match &user {
                Ok(Some(_)) => checked.limiter.succeed(&keys),
                Ok(None) => checked.limiter.fail(&keys),
                Err(_) => {}
            }
            user
        })
        .await??;
    let Some(user) = user else {
        return Err(ApiError::new(ErrorCode::Unauthorized, "wrong handle or password"));
    };
    let auth = state.auth.clone();
    let actor_id = user.actor_id.clone();
    let token = blocking(move || auth.create_session(&actor_id)).await??;
    let mut body = actor_json(&state, &user).await?;
    // A client that keeps the session itself (the CLI, the desktop shell) asks for it as a token; a
    // browser gets only the HttpOnly cookie, so no script of the page ever reads the secret.
    if headers.get(SESSION_TOKEN_HEADER).is_some_and(|v| v == "token") {
        body["token"] = json!(token);
        return Ok(Json(body).into_response());
    }
    let cookie = session_cookie(is_https(&state, &headers), &token, 30 * 24 * 3600);
    Ok(([(header::SET_COOKIE, cookie)], Json(body)).into_response())
}

pub(crate) async fn logout(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    authed: Authed,
) -> ApiResult<Response> {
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

pub(crate) async fn me(State(state): State<Arc<AppState>>, authed: Authed) -> ApiResult<Json<Value>> {
    Ok(Json(actor_json(&state, &authed.user).await?))
}
