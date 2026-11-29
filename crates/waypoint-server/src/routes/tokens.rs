// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The personal access tokens of the signed-in person: list, create, revoke.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use waypoint_api::ErrorCode;

use crate::AppState;
use crate::error::{ApiError, ApiResult, blocking};
use crate::extract::{ApiJson, Authed};

pub(crate) async fn list_tokens(State(state): State<Arc<AppState>>, authed: Authed) -> ApiResult<Json<Value>> {
    authed.require_session()?;
    let auth = state.auth.clone();
    let tokens = blocking(move || auth.tokens(&authed.user.actor_id)).await??;
    Ok(Json(json!(tokens)))
}

#[derive(Deserialize)]
pub(crate) struct NewToken {
    name: String,
}

pub(crate) async fn create_token(
    State(state): State<Arc<AppState>>,
    authed: Authed,
    ApiJson(input): ApiJson<NewToken>,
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

pub(crate) async fn revoke_token(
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
