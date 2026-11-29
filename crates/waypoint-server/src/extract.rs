// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Who is calling: the credential of a request, the checks a cookie needs, the client address.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{ConnectInfo, FromRequest, FromRequestParts, Query, Request};
use axum::http::Method;
use axum::http::header::{self, HeaderMap};
use axum::http::request::Parts;
use serde::de::DeserializeOwned;
use waypoint_api::{ActorKind, ErrorCode};
use waypoint_core::ActorCtx;

use crate::auth::{Credential, User};
use crate::error::{ApiError, ApiResult, blocking};
use crate::{AppState, CSRF_HEADER, SESSION_COOKIE};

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
/// A browser names it on every write and every socket, so there a missing one is refused; a plain read
/// of the same origin may come without it.
fn is_same_origin(state: &AppState, headers: &HeaderMap, is_required: bool) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok()) else {
        return !is_required;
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
            let is_upgrade = parts.headers.contains_key(header::UPGRADE);
            if (!is_read && !has_header) || !is_same_origin(state, &parts.headers, !is_read || is_upgrade) {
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
            is_admin: user.is_admin,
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
    /// configuration is read only. The rpc door, the event stream and the tokens need a signed-in session.
    pub(crate) fn require_session(&self) -> ApiResult<()> {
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
pub(crate) struct ClientIp(pub(crate) String);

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

/// A JSON body whose refusal (not JSON, a missing field, no content type) answers the error body of
/// the core, with the reason serde gives.
pub(crate) struct ApiJson<T>(pub(crate) T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for ApiJson<T> {
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> ApiResult<Self> {
        Json::<T>::from_request(request, state)
            .await
            .map(|Json(value)| ApiJson(value))
            .map_err(|rejection: JsonRejection| ApiError::from_status(rejection.status(), rejection.body_text()))
    }
}

/// A query string, refused as [`ApiJson`] refuses a body.
pub(crate) struct ApiQuery<T>(pub(crate) T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequestParts<S> for ApiQuery<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> ApiResult<Self> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(value)| ApiQuery(value))
            .map_err(|rejection: QueryRejection| ApiError::from_status(rejection.status(), rejection.body_text()))
    }
}
