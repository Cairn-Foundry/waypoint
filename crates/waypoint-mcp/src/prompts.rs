// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The prompts of the server: instruction templates for the client's model, not a model in Waypoint.

use serde_json::{Value, json};

pub struct PromptDef {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub arguments: &'static [(&'static str, &'static str)],
}

pub const PROMPTS: &[PromptDef] = &[
    PromptDef {
        name: "breakdown_project",
        title: "Break a project down",
        description: "Turn an idea into milestones, then into tickets that meet the Definition of Ready.",
        arguments: &[
            (
                "project",
                "Key of the project to plan, or of the project to create (2 to 6 capital letters).",
            ),
            ("idea", "The idea, the goal or the brief, in a few sentences or more."),
        ],
    },
    PromptDef {
        name: "refine_ticket",
        title: "Refine a ticket",
        description: "Complete a draft ticket until it meets the Definition of Ready.",
        arguments: &[("key", "Key of the ticket to refine, for example DEMO-12.")],
    },
];

fn breakdown(project: &str, idea: &str) -> String {
    format!(
        "You are planning the project `{project}` in Waypoint, a local planner whose tickets other people and \
agents will pick up and do. Break the idea below into milestones, then into tickets.\n\n\
Idea:\n{idea}\n\n\
Steps:\n\
1. Call `get_configuration` to learn the ticket types, their description templates, the custom fields \
(note those with `required_for_ready`) and the active Definition of Ready rules.\n\
2. Call `get_project` with key `{project}`. If it does not exist, create it with `create_project` (ask the \
user for its repositories if the idea does not say).\n\
3. Propose 2 to 5 milestones, each a deliverable increment with a one-paragraph goal, and create them with \
`create_milestone` (dates only if the user gave some).\n\
4. Create every ticket in ONE `create_tickets` call. Each ticket gets: a short imperative title; a \
description following the template of its type (context, expected behavior, technical notes); 1 to 5 \
testable `acceptance_criteria`; `subtasks` when useful; its milestone by name; its repository by name when \
the project has several; `labels` sparingly; every custom field marked `required_for_ready`; and \
`depends_on` using `#n` for the n-th ticket of the same call, so dependencies inside the batch need no \
second call. Keep tickets small enough to be done in one sitting; avoid dependency cycles.\n\
5. Leave the tickets in the draft status unless the user asked otherwise: a human reviews them before \
moving them to ready.\n\
6. Finish with a short table: key, title, milestone, depends on, and the Definition of Ready rules still \
missing (the `missing_rules` of each created ticket)."
    )
}

fn refine(key: &str) -> String {
    format!(
        "Refine the Waypoint ticket `{key}` until it meets the Definition of Ready.\n\n\
1. Call `get_ticket` with key `{key}` and read its `dor` report: each rule says whether it is met.\n\
2. Call `get_configuration` for the type templates and the custom fields required for ready.\n\
3. Ask the user only for what you cannot infer. Then fix each unmet rule with `update_ticket`: a \
description that follows the template of the type, the target repository, the milestone, the required \
custom fields, and testable acceptance criteria with `add_acceptance_criteria`.\n\
4. When every rule is met, move it with `set_status` to the ready status; if it answers `dor_not_met`, \
fix the rules it lists and try again.\n\
5. Summarize what changed in a final `add_comment`."
    )
}

pub fn list() -> Value {
    Value::Array(
        PROMPTS
            .iter()
            .map(|p| {
                json!({
                    "name": p.name,
                    "title": p.title,
                    "description": p.description,
                    "arguments": p.arguments.iter().map(|(name, description)| json!({ "name": name, "description": description, "required": true })).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

/// The messages of a prompt, or the name of the first missing argument.
pub fn get(name: &str, arguments: &Value) -> Result<Value, String> {
    let prompt = PROMPTS
        .iter()
        .find(|p| p.name == name)
        .ok_or_else(|| format!("unknown prompt `{name}`"))?;
    let argument = |key: &str| -> Result<String, String> {
        arguments
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| format!("missing argument `{key}`"))
    };
    let text = match name {
        "breakdown_project" => breakdown(&argument("project")?, &argument("idea")?),
        _ => refine(&argument("key")?),
    };
    Ok(json!({
        "description": prompt.description,
        "messages": [{ "role": "user", "content": { "type": "text", "text": text } }],
    }))
}
