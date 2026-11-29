// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Remote profiles seen from the shell: the front names a profile, the shell carries its calls to the
//! server with the token, so a token never reaches the page and the CSP keeps every remote origin out.

use std::sync::OnceLock;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use waypoint_api::{ErrorBody, ErrorCode};
use waypoint_store_sqlite::profiles::{self, Profile, ProfileKind, Profiles};

use crate::error::blocking;

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into()
    })
}

/// A profile as the page sees it: never its token.
#[derive(Debug, Serialize)]
pub struct ProfileInfo {
    pub name: String,
    pub url: String,
    /// False for a profile that holds only a personal access token (added by `waypoint profile add`
    /// for an agent): the server opens /mcp to it, never the rpc door the application needs.
    pub can_open: bool,
}

impl ProfileInfo {
    fn of(name: String, profile: &Profile) -> Self {
        ProfileInfo {
            name,
            url: profile.url.clone(),
            can_open: profile.kind() == ProfileKind::Session,
        }
    }
}

fn load() -> Result<Profiles, ErrorBody> {
    profiles::load().map_err(|message| ErrorBody::new(ErrorCode::Internal, message))
}

/// Changes the profiles file as one step, under the lock the CLI takes too: two commands, threads or
/// processes, changing it at once would otherwise keep only the last change.
fn update<T>(change: impl FnOnce(&mut Profiles) -> Result<T, ErrorBody>) -> Result<T, ErrorBody> {
    let mut refused = None;
    profiles::update(|all| {
        change(all).map_err(|body| {
            let message = body.message.clone();
            refused = Some(body);
            message
        })
    })
    .map_err(|message| refused.unwrap_or_else(|| ErrorBody::new(ErrorCode::Internal, message)))
}

fn profile(name: &str) -> Result<Profile, ErrorBody> {
    let profile = load()?
        .remove(name)
        .ok_or_else(|| ErrorBody::new(ErrorCode::NotFound, format!("no profile {name}")))?;
    // A profile saved before the address rules were tight never sends its token in clear.
    profiles::check_url(&profile.url).map_err(|message| ErrorBody::new(ErrorCode::ValidationFailed, message))?;
    // Unauthorized rather than the 403 the server would give: the page then offers to sign in.
    if profile.kind() == ProfileKind::AgentToken {
        return Err(ErrorBody::new(
            ErrorCode::Unauthorized,
            format!("the profile {name} holds an agent token, which opens MCP only: sign in to open it"),
        ));
    }
    Ok(profile)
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
    let read = response.body_mut().read_to_string();
    if (200..300).contains(&status) {
        // A success the shell cannot read (cut short, too large, a proxy page) is an error, never
        // a `null` the page would show as an empty answer.
        return read
            .map_err(|failure| format!("the answer of the server cannot be read: {failure}"))
            .and_then(|text| {
                serde_json::from_str(&text)
                    .map_err(|_| "the server answered with something that is not JSON".to_owned())
            })
            .map_err(|message| ErrorBody::new(ErrorCode::Internal, message));
    }
    let value: Value = read
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    Err(serde_json::from_value::<ErrorBody>(value).unwrap_or_else(|_| {
        let code = if status == 401 {
            ErrorCode::Unauthorized
        } else {
            ErrorCode::Internal
        };
        ErrorBody::new(code, format!("the server answered HTTP {status}"))
    }))
}

fn unreachable(failure: ureq::Error) -> ErrorBody {
    ErrorBody::new(ErrorCode::Internal, format!("the server cannot be reached: {failure}"))
}

pub fn list() -> Result<Vec<ProfileInfo>, ErrorBody> {
    Ok(load()?
        .into_iter()
        .map(|(name, profile)| ProfileInfo::of(name, &profile))
        .collect())
}

/// Signs in as the member and keeps the session the server gives: a personal access token opens
/// only /mcp, the application needs the whole door. The password is sent once and never stored.
pub fn add(name: &str, url: &str, handle: &str, password: &str) -> Result<ProfileInfo, ErrorBody> {
    let name = name.trim();
    if !is_valid_name(name) {
        return Err(ErrorBody::new(
            ErrorCode::ValidationFailed,
            "a profile name is 1 to 40 lower case letters, digits or dashes",
        ));
    }
    let url = profiles::check_url(url).map_err(|message| ErrorBody::new(ErrorCode::ValidationFailed, message))?;
    let body = serde_json::json!({ "handle": handle.trim(), "password": password });
    let response = agent()
        .post(format!("{url}/api/auth/login"))
        .header("Content-Type", "application/json")
        // The shell keeps the session as a bearer token: the server gives it only to a client that asks.
        .header("X-Waypoint-Session", "token")
        .send(body.to_string())
        .map_err(unreachable)?;
    let session = answer(response)?;
    let token = session["token"]
        .as_str()
        .ok_or_else(|| ErrorBody::new(ErrorCode::Internal, "the server answered without a session"))?;
    let profile = Profile {
        url,
        token: token.to_owned(),
    };
    let info = ProfileInfo::of(name.to_owned(), &profile);
    let fresh = profile.clone();
    let replaced = match update(|all| Ok(all.insert(name.to_owned(), profile))) {
        Ok(replaced) => replaced,
        Err(error) => {
            // A session the file could not keep would stay valid on the server for 30 days, unreachable.
            sign_out(&fresh);
            return Err(error);
        }
    };
    let fresh = fresh.token;
    if let Some(old) = replaced.filter(|old| old.token != fresh) {
        sign_out(&old);
    }
    Ok(info)
}

pub fn remove(name: &str) -> Result<(), ErrorBody> {
    let removed = update(|all| {
        all.remove(name)
            .ok_or_else(|| ErrorBody::new(ErrorCode::NotFound, format!("no profile {name}")))
    })?;
    sign_out(&removed);
    Ok(())
}

/// Ends on its server the session of a profile the shell forgets: the file no longer holds it, but
/// the server would honour it for 30 days. Best effort, after the file changed: a server out of
/// reach never keeps a profile from going, and a personal access token is the person's to revoke.
fn sign_out(profile: &Profile) {
    if profile.kind() != ProfileKind::Session || profiles::check_url(&profile.url).is_err() {
        return;
    }
    let _ = agent()
        .post(format!("{}/api/auth/logout", profile.url))
        .config()
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .header("Authorization", format!("Bearer {}", profile.token))
        .send_empty();
}

/// One core operation on the server of a profile, as its member.
pub fn rpc(name: &str, method: &str, params: &Value) -> Result<Value, ErrorBody> {
    if !is_valid_method(method) {
        return Err(ErrorBody::new(
            ErrorCode::ValidationFailed,
            format!("unknown method `{method}`"),
        ));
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

/// The member behind a profile as the server knows them now: handle, actor and admin right, which the
/// server keeps and may change at any time.
pub fn me(name: &str) -> Result<Value, ErrorBody> {
    let profile = profile(name)?;
    let response = agent()
        .get(format!("{}/api/auth/me", profile.url))
        .header("Authorization", format!("Bearer {}", profile.token))
        .call()
        .map_err(unreachable)?;
    answer(response)
}

#[tauri::command]
pub async fn profile_member(profile: String) -> Result<Value, ErrorBody> {
    blocking(move || me(&profile)).await
}

/// The rpc door of a remote profile: the shell holds the token, the page only names the profile.
#[tauri::command]
pub async fn remote_rpc(profile: String, method: String, params: Value) -> Result<Value, ErrorBody> {
    blocking(move || rpc(&profile, &method, &params)).await
}

#[tauri::command]
pub async fn list_profiles() -> Result<Vec<ProfileInfo>, ErrorBody> {
    blocking(list).await
}

#[tauri::command]
pub async fn add_profile(
    name: String,
    url: String,
    handle: String,
    password: String,
) -> Result<ProfileInfo, ErrorBody> {
    blocking(move || add(&name, &url, &handle, &password)).await
}

#[tauri::command]
pub async fn remove_profile(name: String) -> Result<(), ErrorBody> {
    blocking(move || remove(&name)).await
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

    fn response(status: u16, body: &'static str) -> ureq::http::Response<ureq::Body> {
        ureq::http::Response::builder()
            .status(status)
            .body(ureq::Body::builder().data(body))
            .expect("response")
    }

    #[test]
    fn a_success_that_is_not_json_is_an_error_not_a_null() {
        assert_eq!(
            answer(response(200, "{\"handle\":\"sam\"}")).expect("json")["handle"],
            "sam"
        );
        assert_eq!(
            answer(response(200, "null")).expect("null is a valid answer"),
            Value::Null
        );
        for body in ["", "<html>sign in</html>", "{\"cut"] {
            assert_eq!(answer(response(200, body)).expect_err(body).code, ErrorCode::Internal);
        }
        assert_eq!(
            answer(response(401, "<html>")).expect_err("401").code,
            ErrorCode::Unauthorized
        );
    }

    #[test]
    fn only_a_session_profile_can_be_opened_and_the_page_never_sees_a_token() {
        let session = Profile {
            url: "https://waypoint.example.com".into(),
            token: "wps_demo".into(),
        };
        let agent = Profile {
            url: "https://waypoint.example.com".into(),
            token: "wpt_demo".into(),
        };
        assert!(ProfileInfo::of("team".into(), &session).can_open);
        let info = ProfileInfo::of("agents".into(), &agent);
        assert!(!info.can_open);
        let page = serde_json::to_string(&info).expect("json");
        assert!(page.contains("\"can_open\":false") && !page.contains("wpt_"), "{page}");
    }

    /// The whole path of a profile against a real server: sign in, call the core as the member,
    /// keep the session in the file and never the password; an agent token profile is refused
    /// before the network, and signing in again under its name makes it a session. Every name and
    /// value is invented.
    #[test]
    fn a_profile_signs_in_once_and_calls_the_server_as_its_member() {
        use std::sync::Arc;
        use waypoint_core::Workspace;
        use waypoint_server::auth::AuthStore;
        use waypoint_server::{AppState, Config, router};
        use waypoint_store_sqlite::SqliteStore;

        let dir = tempfile::tempdir().expect("dir");
        let ws = Workspace::new(Arc::new(
            SqliteStore::open(&dir.path().join("server.db")).expect("store"),
        ));
        ws.seed("en").expect("seed");
        let auth = Arc::new(AuthStore::open(&dir.path().join("auth.db")).expect("auth"));
        let sam = ws.create_human("sam", "Sam Example").expect("member");
        auth.add_user(&sam.id, "sam", "a long enough secret", false)
            .expect("user");
        let state = AppState::new(
            ws,
            auth,
            Config {
                web_dir: None,
                public_url: None,
            },
        );
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .expect("listen");
        let url = format!("http://127.0.0.1:{}", listener.local_addr().expect("address").port());
        let auth = state.auth.clone();
        runtime.spawn(async move { axum::serve(listener, router(state)).await });
        let session_of = |name: &str| profiles::load().expect("profiles")[name].token.clone();
        let is_valid = |token: &str| auth.resolve(token).expect("resolve").is_some();
        let file = dir.path().join("profiles.json");
        // SAFETY: the only test of this binary that reads the variable; nothing else runs with it.
        unsafe { std::env::set_var("WAYPOINT_PROFILES", &file) };

        // The commands run on their own threads: changes made at once are all kept.
        let changes: Vec<_> = (0..8)
            .map(|n| {
                std::thread::spawn(move || {
                    update(|all| {
                        all.insert(
                            format!("demo-{n}"),
                            Profile {
                                url: "https://waypoint.example.com".into(),
                                token: "wpt_demo".into(),
                            },
                        );
                        Ok(())
                    })
                })
            })
            .collect();
        for change in changes {
            change.join().expect("joined").expect("changed");
        }
        assert_eq!(list().expect("list").len(), 8, "a change made at once was lost");

        profiles::save(&Profiles::from([(
            "team".to_owned(),
            Profile {
                url: url.clone(),
                token: "wpt_demo".into(),
            },
        )]))
        .expect("agent profile");
        assert!(!list().expect("list")[0].can_open);
        assert_eq!(
            rpc("team", "current_actor", &Value::Null).expect_err("agent only").code,
            ErrorCode::Unauthorized
        );

        let refused = add("team", &url, "sam", "not the password").expect_err("wrong password");
        assert_eq!(refused.code, ErrorCode::Unauthorized);
        add("team", &url, "sam", "a long enough secret").expect("added");
        let first = session_of("team");
        add("team", &url, "sam", "a long enough secret").expect("signed in again");
        assert!(
            !is_valid(&first),
            "the session a new sign-in replaced still opens the server"
        );
        let me = rpc("team", "current_actor", &Value::Null).expect("current actor");
        assert_eq!(me["handle"], "sam");
        let member = super::me("team").expect("member");
        assert_eq!(member["handle"], "sam");
        assert_eq!(member["is_admin"], false);
        let saved = std::fs::read_to_string(&file).expect("profiles");
        assert!(!saved.contains("a long enough secret"), "the password is never stored");
        let listed = list().expect("list");
        assert_eq!(listed.len(), 1);
        assert!(
            listed[0].can_open,
            "signing in again turned the agent profile into a session"
        );
        let kept = session_of("team");
        assert!(is_valid(&kept));
        remove("team").expect("removed");
        assert!(!is_valid(&kept), "a removed profile's session still opens the server");
        assert_eq!(
            rpc("team", "overview", &Value::Null).expect_err("gone").code,
            ErrorCode::NotFound
        );
        // A server out of reach never keeps a profile from going.
        update(|all| {
            let profile = Profile {
                url: "http://127.0.0.1:9".into(),
                token: "wps_demo".into(),
            };
            Ok(all.insert("offline".into(), profile))
        })
        .expect("offline profile");
        remove("offline").expect("removed while unreachable");
        assert!(list().expect("list").is_empty());
    }
}
