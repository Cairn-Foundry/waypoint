// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The HTTP API against a real workspace in a temporary folder. Every person and value is invented.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use futures_util::StreamExt;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use waypoint_api::{ActorKind, NewProject, NewTicket};
use waypoint_core::{ActorCtx, Workspace};
use waypoint_server::auth::AuthStore;
use waypoint_server::{AppState, Config, router};
use waypoint_store_sqlite::SqliteStore;

const PASSWORD: &str = "correct horse battery";

struct Setup {
    _dir: tempfile::TempDir,
    app: Router,
    state: Arc<AppState>,
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().expect("dir");
    let ws = Workspace::new(Arc::new(
        SqliteStore::open(&dir.path().join("waypoint.db")).expect("store"),
    ));
    ws.seed("en").expect("seed");
    let auth = Arc::new(AuthStore::open(&dir.path().join("auth.db")).expect("auth"));
    for (handle, name) in [("sam", "Sam Example"), ("alex", "Alex Sample")] {
        let actor = ws.create_human(handle, name).expect("member");
        auth.add_user(&actor.id, handle, PASSWORD, handle == "sam")
            .expect("user");
    }
    let state = AppState::new(
        ws,
        auth,
        Config {
            web_dir: None,
            public_url: Some("https://waypoint.example.com".into()),
        },
    );
    Setup {
        _dir: dir,
        app: router(state.clone()),
        state,
    }
}

struct Answer {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Value,
}

async fn send(app: &Router, request: Request<Body>) -> Answer {
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.expect("body").to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Answer { status, headers, body }
}

fn post(uri: &str) -> axum::http::request::Builder {
    Request::post(uri).header(header::CONTENT_TYPE, "application/json")
}

fn json_body(value: Value) -> Body {
    Body::from(value.to_string())
}

async fn login(app: &Router, handle: &str) -> Answer {
    let request = post("/api/auth/login")
        .body(json_body(json!({ "handle": handle, "password": PASSWORD })))
        .expect("request");
    send(app, request).await
}

/// Signs in as the CLI and the desktop shell do: they keep the session as a bearer token.
async fn bearer_of(app: &Router, handle: &str) -> String {
    let request = post("/api/auth/login")
        .header("x-waypoint-session", "token")
        .body(json_body(json!({ "handle": handle, "password": PASSWORD })))
        .expect("request");
    let answer = send(app, request).await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.body);
    answer.body["token"].as_str().expect("token").to_owned()
}

async fn rpc(app: &Router, token: &str, method: &str, params: Value) -> Answer {
    let request = post(&format!("/api/rpc/{method}"))
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(json_body(params))
        .expect("request");
    send(app, request).await
}

fn human(state: &AppState, handle: &str) -> ActorCtx {
    let actor = state
        .ws
        .actors()
        .expect("actors")
        .into_iter()
        .find(|a| a.handle == handle)
        .expect("actor");
    ActorCtx {
        actor_id: actor.id,
        kind: ActorKind::Human,
        is_admin: false,
    }
}

fn ready_ticket(state: &AppState) {
    let sam = human(state, "sam");
    state
        .ws
        .create_project(
            &sam,
            NewProject {
                key: "DEMO".into(),
                name: "Demo app".into(),
                description: None,
                color: None,
                icon: None,
                repositories: None,
            },
        )
        .expect("project");
    let ticket: NewTicket = serde_json::from_value(json!({
        "title": "Shared work", "description": "Context", "acceptance_criteria": ["It works"]
    }))
    .expect("ticket");
    state.ws.create_tickets(&sam, "DEMO", vec![ticket]).expect("ticket");
    state
        .ws
        .set_status(&sam, "DEMO-1", "Ready", false, None)
        .expect("ready");
}

#[tokio::test]
async fn health_answers_without_auth() {
    let s = setup();
    let answer = send(
        &s.app,
        Request::get("/api/health").body(Body::empty()).expect("request"),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.body["status"], "ok");
    assert!(answer.headers.get(header::CONTENT_SECURITY_POLICY).is_some());
}

#[tokio::test]
async fn logs_in_refuses_a_wrong_password_and_backs_off() {
    let s = setup();
    let ok = login(&s.app, "sam").await;
    assert_eq!(ok.status, StatusCode::OK);
    assert_eq!(ok.body["actor"]["handle"], "sam");
    assert!(
        ok.body.get("token").is_none(),
        "a browser keeps the HttpOnly cookie, never the secret in a body a script reads"
    );
    let cookie = ok
        .headers
        .get(header::SET_COOKIE)
        .and_then(|c| c.to_str().ok())
        .expect("cookie");
    assert!(
        cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict") && cookie.contains("Secure"),
        "{cookie}"
    );
    for _ in 0..5 {
        let request = post("/api/auth/login")
            .body(json_body(json!({ "handle": "alex", "password": "not the password" })))
            .expect("request");
        assert_eq!(send(&s.app, request).await.status, StatusCode::UNAUTHORIZED);
    }
    let locked = login(&s.app, "alex").await;
    assert_eq!(
        locked.status,
        StatusCode::TOO_MANY_REQUESTS,
        "even the right password waits"
    );
    assert!(locked.headers.get(header::RETRY_AFTER).is_some());
    let other = login(&s.app, "sam").await;
    assert_eq!(
        other.status,
        StatusCode::OK,
        "a lock on one handle never shuts out another member"
    );
}

#[tokio::test]
async fn a_login_refuses_a_long_handle_and_a_large_body_before_any_check() {
    let s = setup();
    let long = post("/api/auth/login")
        .body(json_body(json!({ "handle": "a".repeat(41), "password": PASSWORD })))
        .expect("request");
    let answer = send(&s.app, long).await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer.body["code"], "validation_failed");
    let large = post("/api/auth/login")
        .body(json_body(json!({ "handle": "sam", "password": "x".repeat(8 * 1024) })))
        .expect("request");
    let large = send(&s.app, large).await;
    assert_eq!(large.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(large.body["code"], "validation_failed", "{:?}", large.body);
    assert_eq!(login(&s.app, "sam").await.status, StatusCode::OK);
}

#[tokio::test]
async fn the_api_requires_a_valid_credential() {
    let s = setup();
    let anonymous = post("/api/rpc/overview").body(Body::empty()).expect("request");
    assert_eq!(send(&s.app, anonymous).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        rpc(&s.app, "wps_forged", "overview", json!({})).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        rpc(&s.app, "wpt_forged", "overview", json!({})).await.status,
        StatusCode::UNAUTHORIZED
    );
    let unknown = send(
        &s.app,
        Request::get("/api/nothing").body(Body::empty()).expect("request"),
    )
    .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn writes_are_attributed_to_the_signed_in_member() {
    let s = setup();
    let token = bearer_of(&s.app, "alex").await;
    let created = rpc(
        &s.app,
        &token,
        "create_project",
        json!({ "key": "SAMPLE", "name": "Sample" }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{:?}", created.body);
    let ticket = rpc(
        &s.app,
        &token,
        "create_tickets",
        json!({ "project": "SAMPLE", "tickets": [{ "title": "First" }] }),
    )
    .await;
    assert_eq!(ticket.body[0]["created_by"]["handle"], "alex");
    let refused = rpc(
        &s.app,
        &token,
        "set_status",
        json!({ "key": "SAMPLE-1", "status": "Ready" }),
    )
    .await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.body["code"], "dor_not_met");
    let missing = rpc(&s.app, &token, "get_ticket", json!({ "key": "SAMPLE-9" })).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_cookie_is_secure_behind_a_tls_proxy_without_a_public_url() {
    // A server with no public_url, as the systemd unit ships it, still sits behind a TLS proxy that
    // terminates HTTPS and forwards `X-Forwarded-Proto: https`. The session cookie must be Secure.
    let dir = tempfile::tempdir().expect("dir");
    let ws = Workspace::new(Arc::new(
        SqliteStore::open(&dir.path().join("waypoint.db")).expect("store"),
    ));
    ws.seed("en").expect("seed");
    let auth = Arc::new(AuthStore::open(&dir.path().join("auth.db")).expect("auth"));
    let actor = ws.create_human("sam", "Sam Example").expect("member");
    auth.add_user(&actor.id, "sam", PASSWORD, true).expect("user");
    let state = AppState::new(
        ws,
        auth,
        Config {
            web_dir: None,
            public_url: None,
        },
    );
    let app = router(state);

    let behind_tls = post("/api/auth/login")
        .header("x-forwarded-proto", "https")
        .body(json_body(json!({ "handle": "sam", "password": PASSWORD })))
        .expect("request");
    let cookie = send(&app, behind_tls).await.headers[header::SET_COOKIE]
        .to_str()
        .expect("cookie")
        .to_owned();
    assert!(
        cookie.contains("Secure"),
        "forwarded https must mark the cookie Secure: {cookie}"
    );

    let plain = post("/api/auth/login")
        .body(json_body(json!({ "handle": "sam", "password": PASSWORD })))
        .expect("request");
    let cookie = send(&app, plain).await.headers[header::SET_COOKIE]
        .to_str()
        .expect("cookie")
        .to_owned();
    assert!(
        !cookie.contains("Secure"),
        "plain http keeps the cookie without Secure: {cookie}"
    );
}

#[tokio::test]
async fn a_client_that_asks_for_the_session_gets_it_as_a_token_without_a_cookie() {
    let s = setup();
    let request = post("/api/auth/login")
        .header("x-waypoint-session", "token")
        .body(json_body(json!({ "handle": "sam", "password": PASSWORD })))
        .expect("request");
    let answer = send(&s.app, request).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert!(answer.headers.get(header::SET_COOKIE).is_none());
    let token = answer.body["token"].as_str().expect("token");
    let me = Request::get("/api/auth/me")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .expect("request");
    assert_eq!(send(&s.app, me).await.status, StatusCode::OK);
}

#[tokio::test]
async fn me_answers_an_error_when_the_actors_cannot_be_read() {
    let s = setup();
    let token = bearer_of(&s.app, "sam").await;
    let me = || {
        Request::get("/api/auth/me")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .expect("request")
    };
    assert_eq!(send(&s.app, me()).await.body["actor"]["handle"], "sam");
    let conn = rusqlite::Connection::open(s._dir.path().join("waypoint.db")).expect("open");
    conn.execute_batch("ALTER TABLE actor RENAME TO actor_gone")
        .expect("break");
    let broken = send(&s.app, me()).await;
    assert_eq!(broken.status, StatusCode::INTERNAL_SERVER_ERROR, "{:?}", broken.body);
    assert_eq!(broken.body["code"], "internal");
}

#[tokio::test]
async fn a_cookie_needs_the_csrf_header_and_our_origin() {
    let s = setup();
    let cookie = login(&s.app, "sam").await.headers[header::SET_COOKIE]
        .to_str()
        .expect("cookie")
        .split(';')
        .next()
        .expect("pair")
        .to_owned();
    let me = Request::get("/api/auth/me")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .expect("request");
    assert_eq!(send(&s.app, me).await.status, StatusCode::OK, "a read needs no header");
    let bare = post("/api/rpc/overview")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .expect("request");
    assert_eq!(send(&s.app, bare).await.status, StatusCode::FORBIDDEN);
    let foreign = post("/api/rpc/overview")
        .header(header::COOKIE, &cookie)
        .header("x-waypoint-request", "1")
        .header(header::ORIGIN, "https://attacker.example.net")
        .body(Body::empty())
        .expect("request");
    assert_eq!(send(&s.app, foreign).await.status, StatusCode::FORBIDDEN);
    // A browser names the origin of every write: a cookie write without one is not from our page.
    let nameless = post("/api/rpc/overview")
        .header(header::COOKIE, &cookie)
        .header("x-waypoint-request", "1")
        .body(Body::empty())
        .expect("request");
    assert_eq!(send(&s.app, nameless).await.status, StatusCode::FORBIDDEN);
    let ours = post("/api/rpc/overview")
        .header(header::COOKIE, &cookie)
        .header("x-waypoint-request", "1")
        .header(header::ORIGIN, "https://waypoint.example.com")
        .body(Body::empty())
        .expect("request");
    assert_eq!(send(&s.app, ours).await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_token_opens_mcp_until_revoked() {
    let s = setup();
    let session = bearer_of(&s.app, "sam").await;
    let request = post("/api/tokens")
        .header(header::AUTHORIZATION, format!("Bearer {session}"))
        .body(json_body(json!({ "name": "laptop agent" })))
        .expect("request");
    let created = send(&s.app, request).await;
    assert_eq!(created.status, StatusCode::CREATED);
    let token = created.body["token"].as_str().expect("secret").to_owned();
    assert!(token.starts_with("wpt_"));
    let mcp = |message: Value| {
        post("/mcp")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(json_body(message))
            .expect("request")
    };
    let init = send(&s.app, mcp(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "demo-agent", "version": "1" } } }))).await;
    assert_eq!(init.status, StatusCode::OK);
    assert!(init.body["result"]["protocolVersion"].is_string(), "{:?}", init.body);
    let note = send(
        &s.app,
        mcp(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })),
    )
    .await;
    assert_eq!(note.status, StatusCode::ACCEPTED);
    let captured = send(&s.app, mcp(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "capture", "arguments": { "title": "Idea from an agent" } } }))).await;
    assert_eq!(captured.body["result"]["isError"], json!(false), "{:?}", captured.body);
    let ticket = s.state.ws.get_ticket("INBOX-1").expect("captured");
    assert_eq!(ticket.created_by.handle, "sam", "the token acts as its member");
    let as_agent = rpc(&s.app, &token, "delete_ticket", json!({ "key": "INBOX-1" })).await;
    assert_eq!(
        as_agent.status,
        StatusCode::FORBIDDEN,
        "a token never reaches the full rpc door"
    );
    assert!(s.state.ws.get_ticket("INBOX-1").is_ok());
    let minted = post("/api/tokens")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(json_body(json!({ "name": "another" })))
        .expect("request");
    assert_eq!(
        send(&s.app, minted).await.status,
        StatusCode::FORBIDDEN,
        "a token mints no token"
    );
    let list = send(
        &s.app,
        Request::get("/api/tokens")
            .header(header::AUTHORIZATION, format!("Bearer {session}"))
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    let id = list.body[0]["id"].as_str().expect("id").to_owned();
    assert!(list.body[0]["last_used_at"].is_string());
    let revoke = Request::delete(format!("/api/tokens/{id}"))
        .header(header::AUTHORIZATION, format!("Bearer {session}"))
        .body(Body::empty())
        .expect("request");
    assert_eq!(send(&s.app, revoke).await.status, StatusCode::NO_CONTENT);
    let after = send(&s.app, mcp(json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" }))).await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_token_name_is_refused_as_invalid_and_a_failed_write_as_internal() {
    let s = setup();
    let session = bearer_of(&s.app, "sam").await;
    let create = |name: String| {
        post("/api/tokens")
            .header(header::AUTHORIZATION, format!("Bearer {session}"))
            .body(json_body(json!({ "name": name })))
            .expect("request")
    };
    let long = send(&s.app, create("x".repeat(81))).await;
    assert_eq!(long.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(long.body["code"], "validation_failed");
    let conn = rusqlite::Connection::open(s._dir.path().join("auth.db")).expect("open");
    conn.execute_batch("ALTER TABLE token RENAME TO token_gone")
        .expect("break");
    let failed = send(&s.app, create("demo-agent".into())).await;
    assert_eq!(failed.status, StatusCode::INTERNAL_SERVER_ERROR, "{:?}", failed.body);
    assert_eq!(failed.body["code"], "internal");
    assert_eq!(
        failed.body["message"], "internal error",
        "a storage error never reaches the page"
    );
}

#[tokio::test]
async fn an_mcp_batch_is_bounded_and_flat() {
    let s = setup();
    let actor_id = human(&s.state, "alex").actor_id;
    let (_, token) = s.state.auth.create_token(&actor_id, "demo-agent").expect("token");
    let mcp = |message: Value| {
        post("/mcp")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(json_body(message))
            .expect("request")
    };
    let capture = |id: usize| json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": "capture", "arguments": { "title": "Idea from demo-agent" } } });
    let small: Vec<Value> = (0..32).map(capture).collect();
    let answered = send(&s.app, mcp(Value::Array(small))).await;
    assert_eq!(answered.body.as_array().map(Vec::len), Some(32), "{:?}", answered.body);
    let large: Vec<Value> = (0..33).map(capture).collect();
    let refused = send(&s.app, mcp(Value::Array(large))).await;
    let refusals = refused.body.as_array().expect("one refusal per request");
    assert_eq!(refusals.len(), 33, "{:?}", refused.body);
    assert!(
        refusals
            .iter()
            .enumerate()
            .all(|(id, r)| r["id"] == json!(id) && r["error"]["code"] == -32600)
    );
    let nested = json!([[capture(1), capture(2)], [capture(3)]]);
    let refused = send(&s.app, mcp(nested)).await;
    assert_eq!(refused.body["error"]["code"], -32600, "{:?}", refused.body);
    assert!(s.state.ws.get_ticket("INBOX-32").is_ok());
    assert!(
        s.state.ws.get_ticket("INBOX-33").is_err(),
        "no call of a refused batch ran"
    );
}

#[tokio::test(start_paused = true)]
async fn a_body_that_never_ends_times_out() {
    let s = setup();
    let never = futures_util::stream::pending::<Result<axum::body::Bytes, std::io::Error>>();
    let request = post("/api/auth/login").body(Body::from_stream(never)).expect("request");
    let answer = tokio::time::timeout(Duration::from_secs(120), send(&s.app, request))
        .await
        .expect("the server answered a stalled body");
    assert_eq!(answer.status, StatusCode::REQUEST_TIMEOUT);
    assert_eq!(answer.body["code"], "internal", "a timeout answers an error body too");
    assert!(answer.body["message"].is_string());
}

/// Asserts the refusal carries the error body of the core, never a plain text the front shows as a status.
fn assert_error_body(answer: &Answer, status: StatusCode, code: &str) {
    assert_eq!(answer.status, status, "{:?}", answer.body);
    assert_eq!(answer.body["code"], code, "{:?}", answer.body);
    assert!(
        answer.body["message"].as_str().is_some_and(|m| !m.is_empty()),
        "{:?}",
        answer.body
    );
    let content_type = answer.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok());
    assert_eq!(content_type, Some("application/json"));
}

#[tokio::test]
async fn every_refused_request_answers_an_error_body() {
    let s = setup();
    let session = bearer_of(&s.app, "sam").await;
    let syntax = post("/api/auth/login").body(Body::from("{not json")).expect("request");
    assert_error_body(
        &send(&s.app, syntax).await,
        StatusCode::BAD_REQUEST,
        "validation_failed",
    );
    let no_type = Request::post("/api/auth/login")
        .body(json_body(json!({ "handle": "sam", "password": PASSWORD })))
        .expect("request");
    assert_error_body(
        &send(&s.app, no_type).await,
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "validation_failed",
    );
    let missing = post("/api/tokens")
        .header(header::AUTHORIZATION, format!("Bearer {session}"))
        .body(json_body(json!({})))
        .expect("request");
    let missing = send(&s.app, missing).await;
    assert_error_body(&missing, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(missing.body["message"].as_str().is_some_and(|m| m.contains("name")));
    let query = Request::get("/api/events?after=yesterday")
        .header(header::AUTHORIZATION, format!("Bearer {session}"))
        .body(Body::empty())
        .expect("request");
    assert_error_body(&send(&s.app, query).await, StatusCode::BAD_REQUEST, "validation_failed");
    let not_json = post("/api/rpc/overview")
        .header(header::AUTHORIZATION, format!("Bearer {session}"))
        .body(Body::from("<html>not json</html>"))
        .expect("request");
    assert_error_body(
        &send(&s.app, not_json).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let oversized = post("/api/rpc/capture")
        .header(header::AUTHORIZATION, format!("Bearer {session}"))
        .body(json_body(json!({ "title": "x".repeat(3 * 1024 * 1024) })))
        .expect("request");
    assert_error_body(
        &send(&s.app, oversized).await,
        StatusCode::PAYLOAD_TOO_LARGE,
        "validation_failed",
    );
    assert!(
        s.state.ws.get_ticket("INBOX-1").is_err(),
        "nothing of an oversized body was written"
    );
}

#[tokio::test]
async fn two_members_claiming_at_once_only_one_wins() {
    let s = setup();
    ready_ticket(&s.state);
    let sam = bearer_of(&s.app, "sam").await;
    let alex = bearer_of(&s.app, "alex").await;
    let (first, second) = tokio::join!(
        rpc(&s.app, &sam, "claim_ticket", json!({ "key": "DEMO-1" })),
        rpc(&s.app, &alex, "claim_ticket", json!({ "key": "DEMO-1" }))
    );
    let statuses = [first.status, second.status];
    assert!(
        statuses.contains(&StatusCode::OK) && statuses.contains(&StatusCode::CONFLICT),
        "{statuses:?}"
    );
    let loser = if first.status == StatusCode::OK { second } else { first };
    assert_eq!(loser.body["code"], "already_claimed");
}

async fn serve(state: Arc<AppState>) -> std::net::SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listen");
    let address = listener.local_addr().expect("address");
    let service = router(state).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await });
    address
}

fn events_request(
    address: std::net::SocketAddr,
    token: &str,
) -> tokio_tungstenite::tungstenite::handshake::client::Request {
    let mut request = tokio_tungstenite::tungstenite::client::IntoClientRequest::into_client_request(format!(
        "ws://{address}/api/events"
    ))
    .expect("request");
    request.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {token}").parse().expect("header"),
    );
    request
}

#[tokio::test]
async fn the_event_stream_carries_a_write() {
    let s = setup();
    let token = bearer_of(&s.app, "sam").await;
    let address = serve(s.state.clone()).await;
    let mut request = tokio_tungstenite::tungstenite::client::IntoClientRequest::into_client_request(format!(
        "ws://{address}/api/events"
    ))
    .expect("request");
    // As a browser does it: the token rides in the protocol list.
    request.headers_mut().insert(
        header::SEC_WEBSOCKET_PROTOCOL,
        format!("waypoint, bearer.{token}").parse().expect("header"),
    );
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.expect("connect");
    rpc(&s.app, &token, "capture", json!({ "title": "Seen live" })).await;
    let message = tokio::time::timeout(Duration::from_secs(5), socket.next())
        .await
        .expect("in time")
        .expect("message")
        .expect("ok");
    let events: Value = serde_json::from_str(message.to_text().expect("text")).expect("json");
    assert_eq!(events[0]["kind"], "ticket.created");
}

#[tokio::test]
async fn the_event_stream_opens_to_a_cookie_only_from_our_origin() {
    let s = setup();
    let cookie = login(&s.app, "sam").await.headers[header::SET_COOKIE]
        .to_str()
        .expect("cookie")
        .split(';')
        .next()
        .expect("pair")
        .to_owned();
    let address = serve(s.state.clone()).await;
    let request = |origin: Option<String>| {
        let mut request = tokio_tungstenite::tungstenite::client::IntoClientRequest::into_client_request(format!(
            "ws://{address}/api/events"
        ))
        .expect("request");
        request
            .headers_mut()
            .insert(header::COOKIE, cookie.parse().expect("header"));
        if let Some(origin) = origin {
            request
                .headers_mut()
                .insert(header::ORIGIN, origin.parse().expect("header"));
        }
        request
    };
    match tokio_tungstenite::connect_async(request(None)).await {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
        other => panic!("a cookie without an origin opened the stream: {other:?}"),
    }
    assert!(
        tokio_tungstenite::connect_async(request(Some(format!("http://{address}"))))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn the_event_stream_refuses_a_personal_access_token() {
    let s = setup();
    let session = bearer_of(&s.app, "alex").await;
    let actor_id = human(&s.state, "alex").actor_id;
    let (_, token) = s.state.auth.create_token(&actor_id, "demo-agent").expect("token");
    let address = serve(s.state.clone()).await;
    let refused = tokio_tungstenite::connect_async(events_request(address, &token)).await;
    match refused {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
        other => panic!("a token opened the stream: {other:?}"),
    }
    assert!(
        tokio_tungstenite::connect_async(events_request(address, &session))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn the_event_stream_closes_on_an_oversized_message() {
    use futures_util::SinkExt;
    use tokio_tungstenite::tungstenite::Message;
    let s = setup();
    let session = bearer_of(&s.app, "alex").await;
    let address = serve(s.state.clone()).await;
    let (mut socket, _) = tokio_tungstenite::connect_async(events_request(address, &session))
        .await
        .expect("connect");
    // A peer that keeps writing after the server gave up may see the write itself fail.
    let _ = socket.send(Message::Binary(vec![0u8; 1024 * 1024].into())).await;
    let ended = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match socket.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return,
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert!(ended.is_ok(), "the server kept a 1 MiB message from a client");
}

#[tokio::test]
async fn only_an_administrator_changes_what_every_member_shares() {
    let s = setup();
    let alex = bearer_of(&s.app, "alex").await;
    let sam = bearer_of(&s.app, "sam").await;
    let settings = json!({ "stagnation_days": 30 });
    let refused = rpc(&s.app, &alex, "update_settings", settings.clone()).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert_eq!(
        rpc(&s.app, &alex, "empty_trash", json!({})).await.status,
        StatusCode::FORBIDDEN
    );
    let sam_id = s.state.ws.current_actor(&human(&s.state, "sam")).expect("sam").id;
    let rename = json!({ "id": sam_id, "display_name": "Someone Else" });
    assert_eq!(
        rpc(&s.app, &alex, "rename_actor", rename).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        rpc(&s.app, &alex, "create_label", json!({ "name": "member-made" }))
            .await
            .status,
        StatusCode::FORBIDDEN,
        "the labels are shared configuration"
    );
    let work = rpc(&s.app, &alex, "capture", json!({ "title": "An idea of a member" })).await;
    assert_eq!(
        work.status,
        StatusCode::OK,
        "the work itself stays open to every member"
    );
    assert_eq!(
        rpc(&s.app, &sam, "update_settings", settings).await.status,
        StatusCode::OK
    );
}

/// Read from the table of the core, so a method that changes access is checked as it now is.
#[tokio::test]
async fn every_admin_method_is_refused_to_a_member_and_open_to_an_administrator() {
    use waypoint_core::rpc::{self, Access};
    let s = setup();
    let alex = bearer_of(&s.app, "alex").await;
    let sam = bearer_of(&s.app, "sam").await;
    let admin: Vec<&str> = rpc::methods()
        .filter(|m| rpc::access(m) == Some(Access::Admin))
        .collect();
    assert!(!admin.is_empty());
    for method in admin {
        let refused = rpc(&s.app, &alex, method, json!({})).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{method} is open to a member");
        assert_eq!(refused.body["code"], "forbidden", "{method}");
        let admitted = rpc(&s.app, &sam, method, json!({})).await;
        assert_ne!(
            admitted.status,
            StatusCode::FORBIDDEN,
            "{method} is refused to an administrator: {:?}",
            admitted.body
        );
    }
    for method in rpc::methods().filter(|m| rpc::access(m) == Some(Access::Member)) {
        let answer = rpc(&s.app, &alex, method, json!({})).await;
        assert_ne!(
            answer.status,
            StatusCode::FORBIDDEN,
            "{method} is refused to a member: {:?}",
            answer.body
        );
    }
}

#[tokio::test]
async fn a_member_cannot_revoke_the_token_of_another() {
    let s = setup();
    let sam = bearer_of(&s.app, "sam").await;
    let alex = bearer_of(&s.app, "alex").await;
    let (info, secret) = s
        .state
        .auth
        .create_token(&human(&s.state, "sam").actor_id, "demo-agent")
        .expect("token");
    let revoke = |session: &str| {
        Request::delete(format!("/api/tokens/{}", info.id))
            .header(header::AUTHORIZATION, format!("Bearer {session}"))
            .body(Body::empty())
            .expect("request")
    };
    let refused = send(&s.app, revoke(&alex)).await;
    assert_eq!(refused.status, StatusCode::NOT_FOUND, "{:?}", refused.body);
    assert!(
        s.state.auth.resolve(&secret).expect("resolve").is_some(),
        "the token of another member was revoked"
    );
    assert_eq!(send(&s.app, revoke(&sam)).await.status, StatusCode::NO_CONTENT);
    assert!(s.state.auth.resolve(&secret).expect("resolve").is_none());
}

/// Opens the event stream of `handle`, ends its access with `end`, and waits for the server to
/// close the stream: it checks the session every ten seconds.
async fn assert_the_stream_closes_when(end: impl AsyncFnOnce(&Setup, &str)) {
    let s = setup();
    let session = bearer_of(&s.app, "alex").await;
    let address = serve(s.state.clone()).await;
    let (mut socket, _) = tokio_tungstenite::connect_async(events_request(address, &session))
        .await
        .expect("connect");
    end(&s, &session).await;
    let closed = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            match socket.next().await {
                None | Some(Err(_)) | Some(Ok(tokio_tungstenite::tungstenite::Message::Close(_))) => return,
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert!(closed.is_ok(), "the stream outlived the access");
}

#[tokio::test]
async fn a_logout_ends_the_session_and_clears_its_cookie() {
    let s = setup();
    let session = bearer_of(&s.app, "alex").await;
    assert_eq!(
        rpc(&s.app, &session, "current_actor", Value::Null).await.status,
        StatusCode::OK
    );
    let logout = post("/api/auth/logout")
        .header(header::AUTHORIZATION, format!("Bearer {session}"))
        .body(Body::empty())
        .expect("request");
    let answer = send(&s.app, logout).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    let cookie = answer.headers[header::SET_COOKIE].to_str().expect("cookie");
    assert!(cookie.contains("Max-Age=0"), "{cookie}");
    assert_eq!(
        rpc(&s.app, &session, "current_actor", Value::Null).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn a_disabled_member_opens_neither_door() {
    let s = setup();
    let session = bearer_of(&s.app, "alex").await;
    let actor_id = human(&s.state, "alex").actor_id;
    let (_, token) = s.state.auth.create_token(&actor_id, "demo-agent").expect("token");
    s.state.auth.disable("alex").expect("disable");
    assert_eq!(
        rpc(&s.app, &session, "current_actor", Value::Null).await.status,
        StatusCode::UNAUTHORIZED
    );
    let mcp = post("/mcp")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(json_body(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })))
        .expect("request");
    assert_eq!(send(&s.app, mcp).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_event_stream_closes_after_logout() {
    assert_the_stream_closes_when(async |s: &Setup, session: &str| {
        let logout = post("/api/auth/logout")
            .header(header::AUTHORIZATION, format!("Bearer {session}"))
            .body(Body::empty())
            .expect("request");
        assert_eq!(send(&s.app, logout).await.status, StatusCode::NO_CONTENT);
    })
    .await;
}

#[tokio::test]
async fn the_event_stream_closes_after_a_new_password() {
    assert_the_stream_closes_when(async |s: &Setup, _: &str| {
        s.state
            .auth
            .set_password("alex", "another long secret")
            .expect("passwd");
    })
    .await;
}

#[tokio::test]
async fn the_event_stream_closes_when_the_member_is_disabled() {
    assert_the_stream_closes_when(async |s: &Setup, _: &str| {
        s.state.auth.disable("alex").expect("disable");
    })
    .await;
}

#[tokio::test]
async fn a_member_who_is_not_an_administrator_chooses_their_own_preferences() {
    let s = setup();
    let alex = bearer_of(&s.app, "alex").await;
    let sam = bearer_of(&s.app, "sam").await;
    let chosen = rpc(
        &s.app,
        &alex,
        "update_my_preferences",
        json!({ "theme": "dark", "language": "fr" }),
    )
    .await;
    assert_eq!(chosen.status, StatusCode::OK, "{:?}", chosen.body);
    assert_eq!(chosen.body, json!({ "theme": "dark", "language": "fr" }));
    let read = rpc(&s.app, &alex, "my_preferences", json!({})).await;
    assert_eq!(read.body, json!({ "theme": "dark", "language": "fr" }));
    let other = rpc(&s.app, &sam, "my_preferences", json!({})).await;
    assert_eq!(other.status, StatusCode::OK);
    assert_eq!(other.body, json!({ "theme": "system", "language": "system" }));
}
