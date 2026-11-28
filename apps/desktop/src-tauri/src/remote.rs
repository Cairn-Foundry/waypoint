// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Remote profiles seen from the shell: the front names a profile, the shell carries its calls to the
//! server with the token, so a token never reaches the page and the CSP keeps every remote origin out.

use std::sync::OnceLock;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use waypoint_api::{ErrorBody, ErrorCode};
use waypoint_store_sqlite::profiles::{self, Profile, Profiles};

fn error(code: ErrorCode, message: impl ToString) -> ErrorBody {
    ErrorBody {
        code,
        message: message.to_string(),
        fields: Vec::new(),
        rules: Vec::new(),
    }
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into()
    })
}

/// A profile as the page sees it: never its token.
#[derive(Serialize)]
pub struct ProfileInfo {
    pub name: String,
    pub url: String,
}

fn load() -> Result<Profiles, ErrorBody> {
    profiles::load().map_err(|message| error(ErrorCode::Internal, message))
}

fn profile(name: &str) -> Result<Profile, ErrorBody> {
    load()?
        .remove(name)
        .ok_or_else(|| error(ErrorCode::NotFound, format!("no profile {name}")))
}

pub fn is_valid_name(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// An rpc method is a plain identifier: anything else could walk out of `/api/rpc/`.
pub fn is_valid_method(method: &str) -> bool {
    !method.is_empty() && method.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

fn answer(mut response: ureq::http::Response<ureq::Body>) -> Result<Value, ErrorBody> {
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().unwrap_or_default();
    let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        return Ok(value);
    }
    Err(serde_json::from_value::<ErrorBody>(value).unwrap_or_else(|_| {
        let code = if status == 401 {
            ErrorCode::Unauthorized
        } else {
            ErrorCode::Internal
        };
        error(code, format!("the server answered HTTP {status}"))
    }))
}

fn unreachable(failure: ureq::Error) -> ErrorBody {
    error(ErrorCode::Internal, format!("the server cannot be reached: {failure}"))
}

pub fn list() -> Result<Vec<ProfileInfo>, ErrorBody> {
    Ok(load()?
        .into_iter()
        .map(|(name, profile)| ProfileInfo { name, url: profile.url })
        .collect())
}

/// Checks the token against the server before keeping it, so a typo never lands in the file.
pub fn add(name: &str, url: &str, token: &str) -> Result<ProfileInfo, ErrorBody> {
    let name = name.trim();
    if !is_valid_name(name) {
        return Err(error(
            ErrorCode::ValidationFailed,
            "a profile name is 1 to 40 lower case letters, digits or dashes",
        ));
    }
    let url = profiles::check_url(url).map_err(|message| error(ErrorCode::ValidationFailed, message))?;
    let token = token.trim();
    if token.is_empty() {
        return Err(error(ErrorCode::ValidationFailed, "the token is empty"));
    }
    let response = agent()
        .get(format!("{url}/api/auth/me"))
        .header("Authorization", format!("Bearer {token}"))
        .call()
        .map_err(unreachable)?;
    answer(response)?;
    let mut all = load()?;
    all.insert(
        name.to_owned(),
        Profile {
            url: url.clone(),
            token: token.to_owned(),
        },
    );
    profiles::save(&all).map_err(|message| error(ErrorCode::Internal, message))?;
    Ok(ProfileInfo {
        name: name.to_owned(),
        url,
    })
}

pub fn remove(name: &str) -> Result<(), ErrorBody> {
    let mut all = load()?;
    if all.remove(name).is_none() {
        return Err(error(ErrorCode::NotFound, format!("no profile {name}")));
    }
    profiles::save(&all).map_err(|message| error(ErrorCode::Internal, message))
}

/// One core operation on the server of a profile, as its member.
pub fn rpc(name: &str, method: &str, params: &Value) -> Result<Value, ErrorBody> {
    if !is_valid_method(method) {
        return Err(error(ErrorCode::ValidationFailed, format!("unknown method `{method}`")));
    }
    let profile = profile(name)?;
    let response = agent()
        .post(format!("{}/api/rpc/{method}", profile.url))
        .header("Authorization", format!("Bearer {}", profile.token))
        .header("Content-Type", "application/json")
        .send(params.to_string())
        .map_err(unreachable)?;
    answer(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_methods_are_plain() {
        assert!(is_valid_name("team"));
        assert!(is_valid_name("demo-2"));
        assert!(!is_valid_name(""));
        assert!(!is_valid_name("Team"));
        assert!(!is_valid_name("../x"));
        assert!(is_valid_method("list_tickets"));
        assert!(!is_valid_method("../auth/logout"));
        assert!(!is_valid_method("x?y=1"));
        assert!(!is_valid_method(""));
    }
}
