// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The two doors into the core: the rpc dispatch for the front and MCP over HTTP for agents.

use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use waypoint_api::ErrorCode;
use waypoint_core::rpc::{self, Access};

use crate::AppState;
use crate::error::{ApiError, ApiResult, blocking};
use crate::extract::Authed;

/// The door of the front: the same dispatch as the desktop shell, as the signed-in person.
pub(crate) async fn rpc(
    State(state): State<Arc<AppState>>,
    authed: Authed,
    Path(method): Path<String>,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    authed.require_session()?;
    if !authed.user.is_admin && rpc::access(&method) == Some(Access::Admin) {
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
    let result = blocking(move || rpc::dispatch(&ws, &authed.ctx, &method, params)).await?;
    Ok(Json(result?))
}

/// A batch runs every call in one request: two megabytes of reads kept a core busy for 90 seconds.
const MCP_BATCH_MAX: usize = 32;

fn mcp_refusal(code: i64, message: String) -> Response {
    Json(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": code, "message": message } })).into_response()
}

/// MCP over HTTP: one JSON-RPC message (or batch) per request, answered as JSON, as the token's person.
pub(crate) async fn mcp(State(state): State<Arc<AppState>>, authed: Authed, body: Bytes) -> ApiResult<Response> {
    let message: Value = match serde_json::from_slice(&body) {
        Ok(message) => message,
        Err(error) => return Ok(mcp_refusal(-32700, format!("parse error: {error}"))),
    };
    // A batch inside a batch is not JSON-RPC, and would carry the limit to the power of its depth.
    if let Some(batch) = message.as_array()
        && (batch.len() > MCP_BATCH_MAX || batch.iter().any(Value::is_array))
    {
        // Each request of the batch gets its refusal under its own id: a client waits on none of them.
        let reason = format!("a batch holds {MCP_BATCH_MAX} messages at most, none of them a batch");
        let refusals: Vec<Value> = batch
            .iter()
            .filter_map(|request| request.get("id"))
            .map(|id| json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32600, "message": reason } }))
            .collect();
        return Ok(if refusals.is_empty() {
            mcp_refusal(-32600, reason)
        } else {
            Json(refusals).into_response()
        });
    }
    let ws = state.ws.clone();
    let answer = blocking(move || waypoint_mcp::Server::for_actor(ws, authed.ctx).handle(message)).await?;
    Ok(match answer {
        Some(answer) => Json(answer).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    })
}
