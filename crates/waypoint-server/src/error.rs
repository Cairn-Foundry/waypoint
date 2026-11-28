// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The refusals of the HTTP API: the status and the error body of the core, whatever failed.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use waypoint_api::{ErrorBody, ErrorCode};

use crate::auth;

/// A refused request: the status and the body of the core, whatever failed.
pub struct ApiError(StatusCode, ErrorBody);

impl ApiError {
    pub(crate) fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        ApiError(status_of(code), ErrorBody::new(code, message))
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
