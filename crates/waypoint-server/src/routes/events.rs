// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The WebSocket of the activity: every new entry, pushed to the people who may still see it.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use serde::Deserialize;

use crate::AppState;
use crate::error::{ApiResult, blocking};
use crate::extract::{ApiQuery, Authed};

const EVENTS_EVERY: Duration = Duration::from_secs(1);
/// The page never writes to the stream: anything larger than a control message closes it, rather
/// than letting one connection buffer the 64 MiB a WebSocket message may otherwise hold.
const MAX_INCOMING: usize = 4 * 1024;

#[derive(Deserialize)]
pub(crate) struct EventsQuery {
    after: Option<i64>,
}

pub(crate) async fn events(
    State(state): State<Arc<AppState>>,
    authed: Authed,
    ApiQuery(query): ApiQuery<EventsQuery>,
    upgrade: WebSocketUpgrade,
) -> ApiResult<Response> {
    authed.require_session()?;
    let ws = state.ws.clone();
    let after = match query.after {
        Some(after) => after,
        None => blocking(move || ws.last_activity_id()).await??,
    };
    Ok(upgrade
        .protocols(["waypoint"])
        .max_message_size(MAX_INCOMING)
        .max_frame_size(MAX_INCOMING)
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
