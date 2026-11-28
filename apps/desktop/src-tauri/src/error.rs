// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! How a command fails: the error body of the core, so the front reads every refusal the same way.

use waypoint_api::{ErrorBody, ErrorCode};

pub fn internal(message: impl ToString) -> ErrorBody {
    ErrorBody::new(ErrorCode::Internal, message.to_string())
}

pub fn from_core(error: waypoint_core::Error) -> ErrorBody {
    error.body()
}

/// Runs the work of a command off the main thread, so the window stays responsive while the
/// database is busy; a panic in it answers an internal error.
pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ErrorBody> + Send + 'static,
) -> Result<T, ErrorBody> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(internal)?
}
