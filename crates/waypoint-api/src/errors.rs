// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The stable error codes every entry point answers with, so a model or a script can act on them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::DorRule;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    NotFound,
    ValidationFailed,
    DorNotMet,
    NotReady,
    Blocked,
    AlreadyClaimed,
    Conflict,
    Unauthorized,
    Forbidden,
    Internal,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::NotFound => "not_found",
            ErrorCode::ValidationFailed => "validation_failed",
            ErrorCode::DorNotMet => "dor_not_met",
            ErrorCode::NotReady => "not_ready",
            ErrorCode::Blocked => "blocked",
            ErrorCode::AlreadyClaimed => "already_claimed",
            ErrorCode::Conflict => "conflict",
            ErrorCode::Unauthorized => "unauthorized",
            ErrorCode::Forbidden => "forbidden",
            ErrorCode::Internal => "internal",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct FieldIssue {
    pub field: String,
    pub message: String,
}

/// What an entry point sends back when a call fails.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ErrorBody {
    pub code: ErrorCode,
    pub message: String,
    /// For `validation_failed`: the fields at fault.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldIssue>,
    /// For `dor_not_met`: the rules the ticket does not meet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<DorRule>,
}

impl ErrorBody {
    /// An error with a code and a message only, as the entry points build their own refusals.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        ErrorBody {
            code,
            message: message.into(),
            fields: Vec::new(),
            rules: Vec::new(),
        }
    }
}
