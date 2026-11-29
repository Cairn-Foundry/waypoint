// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The MCP server of Waypoint over stdio: JSON-RPC 2.0, one message per line, every client an actor.

use std::io::{self, BufRead, Write};

use serde_json::{Value, json};
use waypoint_api::ActorKind;
use waypoint_core::{ActorCtx, Result, Workspace};

pub mod prompts;
pub mod readable;
pub mod tools;

/// The protocol versions this server speaks, newest first.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// A message longer than this is refused: a client cannot make the server hold an unbounded line.
pub const MAX_LINE_BYTES: usize = 8 * 1024 * 1024;

const DEFAULT_CLIENT: &str = "mcp-client";

const INSTRUCTIONS: &str = "Waypoint holds projects, milestones and tickets. Tickets are always named by their key \
(DEMO-12). Work flows through status categories: triage (Inbox), draft (to refine), ready (meets the Definition of \
Ready, anyone may take it), in_progress, done, cancelled. To work on a ticket: find one with get_overview or \
list_tickets (category ready, blocked false), read it with get_ticket, take it with claim_ticket (atomic: if it \
answers already_claimed, pick another), comment your progress with add_comment, check its acceptance criteria with \
set_checklist_item, attach your merge request with add_link, then move it with set_status (for example to its review \
or done status), or hand it back with release_ticket. To plan, use the breakdown_project prompt. Nothing can be \
deleted through this server.";

pub struct Server {
    ws: Workspace,
    actor_override: Option<String>,
    ctx: Option<ActorCtx>,
}

fn response(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn failure(id: &Value, code: i64, message: impl Into<String>) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message.into() } })
}

impl Server {
    /// `actor_override` replaces the name the client gives at initialization (`waypoint mcp --actor`).
    pub fn new(ws: Workspace, actor_override: Option<String>) -> Self {
        Server {
            ws,
            actor_override,
            ctx: None,
        }
    }

    /// A server whose actor is already known, as the HTTP endpoint of `waypoint-server` knows it from
    /// the token of the request: the name the client gives is then ignored.
    pub fn for_actor(ws: Workspace, ctx: ActorCtx) -> Self {
        // A model works through this door even with a person's token: it never manages what every member
        // shares, and the rules kept for a human hold against it as against any agent.
        Server {
            ws,
            actor_override: None,
            ctx: Some(ActorCtx {
                kind: ActorKind::Agent,
                is_admin: false,
                ..ctx
            }),
        }
    }

    /// The actor of this session. A client never acts as the human, even if it borrows the human's name.
    fn actor(&mut self, client_name: Option<&str>) -> Result<ActorCtx> {
        if let Some(ctx) = &self.ctx {
            return Ok(ctx.clone());
        }
        let name = self
            .actor_override
            .clone()
            .or_else(|| client_name.map(str::to_owned))
            .filter(|n| !n.trim().is_empty());
        let name = name.unwrap_or_else(|| DEFAULT_CLIENT.into());
        let mut ctx = self.ws.ensure_agent(&name)?;
        if ctx.kind == ActorKind::Human {
            ctx = self.ws.ensure_agent(&format!("{name}-agent"))?;
        }
        self.ctx = Some(ctx.clone());
        Ok(ctx)
    }

    /// Answers one JSON-RPC message; `None` for a notification, which gets no answer.
    pub fn handle(&mut self, message: Value) -> Option<Value> {
        if let Value::Array(batch) = message {
            if batch.is_empty() {
                return Some(failure(&Value::Null, -32600, "invalid request: an empty batch"));
            }
            let answers: Vec<Value> = batch.into_iter().filter_map(|m| self.handle_one(m)).collect();
            return (!answers.is_empty()).then_some(Value::Array(answers));
        }
        self.handle_one(message)
    }

    /// One message of a batch, or a message alone: only an object is a request, a batch inside a
    /// batch is not JSON-RPC.
    fn handle_one(&mut self, message: Value) -> Option<Value> {
        if !message.is_object() {
            return Some(failure(&Value::Null, -32600, "invalid request"));
        }
        let id = message.get("id").cloned();
        // JSON-RPC allows only these: an answer must never echo an object or an array as an id.
        if id
            .as_ref()
            .is_some_and(|id| !(id.is_string() || id.is_number() || id.is_null()))
        {
            return Some(failure(
                &Value::Null,
                -32600,
                "invalid request: an id is a string, a number or null",
            ));
        }
        let Some(method) = message.get("method").and_then(Value::as_str).map(str::to_owned) else {
            // A response from the client (to a request this server never sends) or garbage.
            return id.map(|id| failure(&id, -32600, "invalid request"));
        };
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let id = id?;
        Some(self.request(&id, &method, params))
    }

    fn request(&mut self, id: &Value, method: &str, params: Value) -> Value {
        match method {
            "initialize" => {
                let client = params.pointer("/clientInfo/name").and_then(Value::as_str);
                if let Err(error) = self.actor(client) {
                    return failure(id, -32603, error.to_string());
                }
                let asked = params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or(PROTOCOL_VERSIONS[0]);
                let version = PROTOCOL_VERSIONS
                    .iter()
                    .find(|v| **v == asked)
                    .copied()
                    .unwrap_or(PROTOCOL_VERSIONS[0]);
                response(
                    id,
                    json!({
                        "protocolVersion": version,
                        "capabilities": { "tools": { "listChanged": false }, "prompts": { "listChanged": false } },
                        "serverInfo": { "name": "waypoint", "title": "Waypoint", "version": env!("CARGO_PKG_VERSION") },
                        "instructions": INSTRUCTIONS,
                    }),
                )
            }
            "ping" => response(id, json!({})),
            "tools/list" => {
                let tools: Vec<Value> = tools::tools()
                    .iter()
                    .map(|tool| {
                        json!({
                            "name": tool.name,
                            "title": tool.title,
                            "description": tool.description,
                            "inputSchema": (tool.input)(),
                            "annotations": {
                                "title": tool.title,
                                "readOnlyHint": tool.effect == tools::Effect::Read,
                                "destructiveHint": tool.effect == tools::Effect::Destructive,
                                "openWorldHint": false,
                            },
                        })
                    })
                    .collect();
                response(id, json!({ "tools": tools }))
            }
            "tools/call" => {
                let Some(name) = params.get("name").and_then(Value::as_str) else {
                    return failure(id, -32602, "tools/call needs a tool name");
                };
                if !tools::tools().iter().any(|tool| tool.name == name) {
                    return failure(id, -32602, format!("unknown tool `{name}`"));
                }
                let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
                let ctx = match self.actor(None) {
                    Ok(ctx) => ctx,
                    Err(error) => return failure(id, -32603, error.to_string()),
                };
                response(id, self.call_tool(&ctx, name, arguments))
            }
            "prompts/list" => response(id, json!({ "prompts": prompts::list() })),
            "prompts/get" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
                let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
                match prompts::get(name, &arguments) {
                    Ok(result) => response(id, result),
                    Err(message) => failure(id, -32602, message),
                }
            }
            "resources/list" => response(id, json!({ "resources": [] })),
            other => failure(id, -32601, format!("method `{other}` not found")),
        }
    }

    /// A tool result: structured content plus the same in text, or an error the model can act on.
    fn call_tool(&self, ctx: &ActorCtx, name: &str, arguments: Value) -> Value {
        match tools::call(&self.ws, ctx, name, arguments) {
            Ok((structured, summary)) => {
                let text = format!("{summary}\n{}", serde_json::to_string(&structured).unwrap_or_default());
                json!({ "content": [{ "type": "text", "text": text }], "structuredContent": structured, "isError": false })
            }
            Err(error) => {
                let body = error.body();
                let text = format!(
                    "error {}: {}",
                    body.code.as_str(),
                    serde_json::to_string(&body).unwrap_or_default()
                );
                json!({ "content": [{ "type": "text", "text": text }], "structuredContent": body, "isError": true })
            }
        }
    }
}

/// Reads one line of at most `limit` bytes. `Ok(None)` at the end of input; an overlong line is
/// consumed to its end and reported as `Err(InvalidData)`, the last one too when no newline ends it.
fn read_line(input: &mut impl BufRead, buffer: &mut Vec<u8>, limit: usize) -> io::Result<Option<()>> {
    buffer.clear();
    let mut is_overlong = false;
    loop {
        let available = input.fill_buf()?;
        if available.is_empty() {
            return if is_overlong {
                Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"))
            } else if buffer.is_empty() {
                Ok(None)
            } else {
                Ok(Some(()))
            };
        }
        let newline = available.iter().position(|b| *b == b'\n');
        let chunk = &available[..newline.unwrap_or(available.len())];
        let used = newline.map_or(available.len(), |at| at + 1);
        if !is_overlong {
            if buffer.len() + chunk.len() > limit {
                is_overlong = true;
                buffer.clear();
            } else {
                buffer.extend_from_slice(chunk);
            }
        }
        input.consume(used);
        if newline.is_some() {
            return if is_overlong {
                Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"))
            } else {
                Ok(Some(()))
            };
        }
    }
}

/// Serves MCP on the given streams until the input closes.
pub fn serve(server: &mut Server, mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut buffer = Vec::new();
    loop {
        let answer = match read_line(&mut input, &mut buffer, MAX_LINE_BYTES) {
            Ok(None) => return Ok(()),
            Ok(Some(())) => {
                // Bytes that are not UTF-8 are a parse error, as over HTTP: read with a replacement
                // character, a write would go through with a text the client never sent.
                match std::str::from_utf8(&buffer) {
                    Ok(line) if line.trim().is_empty() => continue,
                    Ok(line) => match serde_json::from_str::<Value>(line) {
                        Ok(message) => server.handle(message),
                        Err(_) => Some(failure(&Value::Null, -32700, "parse error")),
                    },
                    Err(_) => Some(failure(&Value::Null, -32700, "parse error: the message is not UTF-8")),
                }
            }
            Err(error) if error.kind() == io::ErrorKind::InvalidData => Some(failure(
                &Value::Null,
                -32600,
                format!("message larger than {MAX_LINE_BYTES} bytes"),
            )),
            Err(error) => return Err(error),
        };
        if let Some(answer) = answer {
            serde_json::to_writer(&mut output, &answer)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
}

/// Serves MCP on the standard input and output of the process.
pub fn run_stdio(ws: Workspace, actor_override: Option<String>) -> io::Result<()> {
    let mut server = Server::new(ws, actor_override);
    let stdin = io::stdin();
    serve(&mut server, stdin.lock(), io::stdout().lock())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lines_and_refuses_overlong_ones() {
        let data = b"short\n0123456789abcdef\nlast".to_vec();
        let mut input = io::BufReader::with_capacity(4, &data[..]);
        let mut buffer = Vec::new();
        assert!(read_line(&mut input, &mut buffer, 8).expect("first").is_some());
        assert_eq!(buffer, b"short");
        assert_eq!(
            read_line(&mut input, &mut buffer, 8).expect_err("long").kind(),
            io::ErrorKind::InvalidData
        );
        assert!(read_line(&mut input, &mut buffer, 8).expect("last").is_some());
        assert_eq!(buffer, b"last");
        assert!(read_line(&mut input, &mut buffer, 8).expect("end").is_none());
    }

    /// A last message past the limit, with no newline after it, is refused like any other.
    #[test]
    fn refuses_an_overlong_last_line() {
        let data = b"short\n0123456789abcdef".to_vec();
        let mut input = io::BufReader::with_capacity(4, &data[..]);
        let mut buffer = Vec::new();
        assert!(read_line(&mut input, &mut buffer, 8).expect("first").is_some());
        assert_eq!(
            read_line(&mut input, &mut buffer, 8).expect_err("long").kind(),
            io::ErrorKind::InvalidData
        );
        assert!(read_line(&mut input, &mut buffer, 8).expect("end").is_none());
    }

    /// A person's token lends its member to a model, never the rules kept for a human.
    #[test]
    fn a_session_opened_for_a_person_acts_as_an_agent() {
        let ws = Workspace::new(std::sync::Arc::new(
            waypoint_store_sqlite::SqliteStore::in_memory().expect("store"),
        ));
        ws.initialize("en", "Sam Example").expect("init");
        let human = ws.human_ctx().expect("human");
        let mut server = Server::for_actor(ws, human.clone());
        let ctx = server.actor(Some("demo-agent")).expect("actor");
        assert_eq!(ctx.actor_id, human.actor_id);
        assert_eq!(ctx.kind, ActorKind::Agent);
        assert!(!ctx.is_admin);
    }
}
