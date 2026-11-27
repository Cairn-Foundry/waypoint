// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The typed errors of the core, each carrying the stable code the entry points expose.

use waypoint_api::{DorRule, ErrorBody, ErrorCode, FieldIssue};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} not found")]
    NotFound(String),
    #[error("validation failed: {}", .0.iter().map(|issue| format!("{}: {}", issue.field, issue.message)).collect::<Vec<_>>().join("; "))]
    Validation(Vec<FieldIssue>),
    #[error("the Definition of Ready is not met: {}", .0.iter().map(|rule| rule.as_str()).collect::<Vec<_>>().join(", "))]
    DorNotMet(Vec<DorRule>),
    #[error("{0}")]
    NotReady(String),
    #[error("{0}")]
    Blocked(String),
    #[error("{0}")]
    AlreadyClaimed(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Unauthorized(String),
    #[error("{0}")]
    Forbidden(String),
    #[error("storage error: {0}")]
    Storage(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub fn invalid(field: impl Into<String>, message: impl Into<String>) -> Self {
        Error::Validation(vec![FieldIssue {
            field: field.into(),
            message: message.into(),
        }])
    }

    pub fn not_found(what: impl Into<String>) -> Self {
        Error::NotFound(what.into())
    }

    pub fn code(&self) -> ErrorCode {
        match self {
            Error::NotFound(_) => ErrorCode::NotFound,
            Error::Validation(_) => ErrorCode::ValidationFailed,
            Error::DorNotMet(_) => ErrorCode::DorNotMet,
            Error::NotReady(_) => ErrorCode::NotReady,
            Error::Blocked(_) => ErrorCode::Blocked,
            Error::AlreadyClaimed(_) => ErrorCode::AlreadyClaimed,
            Error::Conflict(_) => ErrorCode::Conflict,
            Error::Unauthorized(_) => ErrorCode::Unauthorized,
            Error::Forbidden(_) => ErrorCode::Forbidden,
            Error::Storage(_) => ErrorCode::Internal,
        }
    }

    pub fn body(&self) -> ErrorBody {
        ErrorBody {
            code: self.code(),
            message: self.to_string(),
            fields: match self {
                Error::Validation(issues) => issues.clone(),
                _ => Vec::new(),
            },
            rules: match self {
                Error::DorNotMet(rules) => rules.clone(),
                _ => Vec::new(),
            },
        }
    }
}

/// Collects the issues of an input before refusing it whole, so a caller fixes every field at once.
#[derive(Default)]
pub struct Issues(Vec<FieldIssue>);

impl Issues {
    pub fn push(&mut self, field: impl Into<String>, message: impl Into<String>) {
        self.0.push(FieldIssue {
            field: field.into(),
            message: message.into(),
        });
    }

    pub fn check(&mut self, is_valid: bool, field: impl Into<String>, message: impl Into<String>) {
        if !is_valid {
            self.push(field, message);
        }
    }

    pub fn finish(self) -> Result<()> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Error::Validation(self.0))
        }
    }
}
