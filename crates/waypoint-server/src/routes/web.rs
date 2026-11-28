// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The web front: its files or a page saying how to build them, and the headers every answer carries.

use axum::http::header::{self, HeaderValue};
use axum::response::{Html, Response};
use waypoint_api::ErrorCode;

use crate::error::ApiError;

const FRONT_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
font-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

pub(crate) async fn missing_front() -> Html<&'static str> {
    Html(
        "<!doctype html><meta charset=\"utf-8\"><title>Waypoint</title>\
         <p>The web front is not built. Build it with <code>pnpm install &amp;&amp; pnpm --filter @waypoint/desktop web:build</code>, \
         then start the server with <code>--web apps/desktop/dist</code>.</p>",
    )
}

pub(crate) async fn api_not_found() -> ApiError {
    ApiError::new(ErrorCode::NotFound, "no such endpoint")
}

/// Security headers on every answer; the strict policy fits the front as it is built.
pub(crate) async fn security_headers(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(FRONT_CSP));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert("cross-origin-opener-policy", HeaderValue::from_static("same-origin"));
    response
}
