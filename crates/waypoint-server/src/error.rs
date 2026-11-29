// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The refusals of the HTTP API: the status and the error body of the core, whatever failed.

use axum::Json;
use axum::http::header::{self, HeaderValue};
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use waypoint_api::{ErrorBody, ErrorCode};

use crate::auth;

/// A refused request: the status and the body of the core, whatever failed.
pub struct ApiError(StatusCode, ErrorBody);

impl ApiError {
    pub(crate) fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        ApiError(status_of(code), ErrorBody::new(code, message))
    }

    /// A refusal that comes with only an HTTP status (an extractor, a layer): the status is kept and
    /// the body is the one the core would give, so a client reads a code and a message, not a status.
    pub(crate) fn from_status(status: StatusCode, message: impl Into<String>) -> Self {
        let code = match status {
            StatusCode::UNAUTHORIZED => ErrorCode::Unauthorized,
            StatusCode::FORBIDDEN => ErrorCode::Forbidden,
            StatusCode::NOT_FOUND => ErrorCode::NotFound,
            StatusCode::REQUEST_TIMEOUT => ErrorCode::Internal,
            status if status.is_client_error() => ErrorCode::ValidationFailed,
            _ => ErrorCode::Internal,
        };
        let message = match status {
            StatusCode::PAYLOAD_TOO_LARGE => "the request body is too large".to_owned(),
            StatusCode::REQUEST_TIMEOUT => "the request was not received in time".to_owned(),
            _ => message.into(),
        };
        ApiError(status, ErrorBody::new(code, message))
    }

    pub(crate) fn internal(error: impl std::fmt::Display) -> Self {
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

pub(crate) type ApiResult<T> = Result<T, ApiError>;

pub(crate) async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> ApiResult<T> {
    tokio::task::spawn_blocking(work).await.map_err(ApiError::internal)
}

/// Gives every refusal of the API a JSON error body: the timeout, the body limit and the rejections
/// of axum answer plain text or nothing, which a client could only show as "HTTP 413". The front
/// files keep their own answers.
pub(crate) async fn json_errors(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let is_api = is_api_path(request.uri());
    let response = next.run(request).await;
    let status = response.status();
    let is_json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"));
    if !is_api || is_json || !(status.is_client_error() || status.is_server_error()) {
        return response;
    }
    let reason = status.canonical_reason().unwrap_or("refused").to_lowercase();
    let (mut parts, _) = response.into_parts();
    let (_, body) = ApiError::from_status(status, reason).into_response().into_parts();
    parts.headers.remove(header::CONTENT_LENGTH);
    parts
        .headers
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    Response::from_parts(parts, body)
}

fn is_api_path(uri: &Uri) -> bool {
    uri.path().starts_with("/api/") || uri.path() == "/mcp"
}
