// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The pure rules of the domain: keys, Definition of Ready, blocking, stagnation, input checks.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use waypoint_api::{Category, CustomField, DorCheck, DorReport, DorRule, DorSettings, FieldType, Link, LinkKind};

pub mod position;

pub const INBOX_KEY: &str = "INBOX";
pub const TITLE_MAX: usize = 200;
pub const NAME_MAX: usize = 80;
pub const TEXT_MAX: usize = 100_000;

/// A project key: 2 to 6 capital letters, `INBOX` excepted.
pub fn is_valid_project_key(key: &str) -> bool {
    (2..=6).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_uppercase()) && key != INBOX_KEY
}

/// A custom field key: snake_case, starting with a letter, 64 characters at most.
pub fn is_valid_field_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key.as_bytes()[0].is_ascii_lowercase()
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && !key.ends_with('_')
        && !key.contains("__")
}

pub fn is_valid_color(color: &str) -> bool {
    color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Only the canonical `YYYY-MM-DD`: dates are compared as text, so `2026-1-5` would sort wrong.
pub fn is_valid_date(date: &str) -> bool {
    NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok_and(|parsed| parsed.format("%Y-%m-%d").to_string() == date)
}

/// Only web links: a `javascript:` or `file:` URL in a ticket would be a trap for whoever clicks it.
pub fn is_valid_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && url.len() <= 2048
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
        && url.len() > lower.find("://").map_or(0, |i| i + 3)
}

/// Splits `SNOW-12` into its project key and number.
pub fn parse_ticket_key(key: &str) -> Option<(String, u32)> {
    let (project, number) = key.trim().rsplit_once('-')?;
    let number: u32 = number.parse().ok()?;
    let project = project.to_ascii_uppercase();
    (number > 0 && (project == INBOX_KEY || is_valid_project_key(&project))).then_some((project, number))
}

pub fn ticket_key(project_key: Option<&str>, number: u32) -> String {
    format!("{}-{number}", project_key.unwrap_or(INBOX_KEY))
}

/// Finds the first `#KEY` token naming a project in a captured title and returns the title without it.
/// A `#word` that names no project (`#perf`, `#ui`) is ordinary text and stays in the title.
pub fn split_capture_title(title: &str, is_project: impl Fn(&str) -> bool) -> (String, Option<String>) {
    let mut project = None;
    let words: Vec<&str> = title
        .split_whitespace()
        .filter(|word| {
            if project.is_none()
                && let Some(key) = word.strip_prefix('#')
            {
                let key = key.to_ascii_uppercase();
                if is_valid_project_key(&key) && is_project(&key) {
                    project = Some(key);
                    return false;
                }
            }
            true
        })
        .collect();
    (words.join(" "), project)
}

/// A value counts as filled when it says something: not null, not empty text, not an empty list, not false.
pub fn is_filled(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) => !text.trim().is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Bool(flag)) => *flag,
        Some(_) => true,
    }
}

pub fn field_applies(field: &CustomField, type_id: &str) -> bool {
    field.archived_at.is_none() && (field.type_ids.is_empty() || field.type_ids.iter().any(|id| id == type_id))
}

/// What the Definition of Ready looks at on one ticket.
pub struct DorInput<'a> {
    pub has_project: bool,
    pub description: &'a str,
    /// The template of the ticket type: a description left as the template says nothing yet.
    pub template: &'a str,
    pub criteria: u32,
    pub project_has_repositories: bool,
    pub has_repository: bool,
    pub has_milestone: bool,
    pub type_id: &'a str,
    /// Values by field id.
    pub values: &'a HashMap<String, Value>,
}

pub fn active_dor_rules(settings: &DorSettings) -> Vec<DorRule> {
    let mut rules = vec![DorRule::Project];
    if settings.description {
        rules.push(DorRule::Description);
    }
    if settings.acceptance_criterion {
        rules.push(DorRule::AcceptanceCriterion);
    }
    if settings.repository {
        rules.push(DorRule::Repository);
    }
    if settings.milestone {
        rules.push(DorRule::Milestone);
    }
    rules.push(DorRule::RequiredFields);
    rules
}

pub fn evaluate_dor(input: &DorInput<'_>, settings: &DorSettings, fields: &[CustomField]) -> DorReport {
    let checks: Vec<DorCheck> = active_dor_rules(settings)
        .into_iter()
        .map(|rule| {
            let mut missing_fields = Vec::new();
            let is_met = match rule {
                DorRule::Project => input.has_project,
                DorRule::Description => {
                    let text = input.description.trim();
                    !text.is_empty() && text != input.template.trim()
                }
                DorRule::AcceptanceCriterion => input.criteria > 0,
                DorRule::Repository => !input.project_has_repositories || input.has_repository,
                DorRule::Milestone => input.has_milestone,
                DorRule::RequiredFields => {
                    missing_fields = fields
                        .iter()
                        .filter(|field| field.required_for_ready && field_applies(field, input.type_id))
                        .filter(|field| !is_filled(input.values.get(&field.id)))
                        .map(|field| field.key.clone())
                        .collect();
                    missing_fields.is_empty()
                }
            };
            DorCheck {
                rule,
                is_met,
                missing_fields,
            }
        })
        .collect();
    DorReport {
        is_met: checks.iter().all(|check| check.is_met),
        checks,
    }
}

pub fn unmet_rules(report: &DorReport) -> Vec<DorRule> {
    report
        .checks
        .iter()
        .filter(|check| !check.is_met)
        .map(|check| check.rule)
        .collect()
}

/// True when adding `ticket -> depends_on` would close a loop in `edges` (`(ticket, depends_on)` pairs).
pub fn creates_cycle(edges: &[(String, String)], ticket: &str, depends_on: &str) -> bool {
    if ticket == depends_on {
        return true;
    }
    let mut graph: HashMap<&str, Vec<&str>> = HashMap::new();
    for (from, to) in edges {
        graph.entry(from.as_str()).or_default().push(to.as_str());
    }
    let mut stack = vec![depends_on];
    let mut seen = HashSet::new();
    while let Some(node) = stack.pop() {
        if node == ticket {
            return true;
        }
        if seen.insert(node) {
            stack.extend(graph.get(node).into_iter().flatten().copied());
        }
    }
    false
}

/// True when a dependency, in `category` with `links`, is far enough along for the work that depends on
/// it to start on top of it: in progress with a merge request, as stacked merge requests are. The
/// SQLite store holds the same rule in SQL (`HOLDS_START_SQL`).
pub fn is_stacked_dependency(category: Category, links: &[Link]) -> bool {
    category == Category::InProgress && links.iter().any(|link| link.kind == LinkKind::MergeRequest)
}

pub fn parse_time(time: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(time)
        .ok()
        .map(|time| time.with_timezone(&Utc))
}

pub fn days_since(time: &str, now: DateTime<Utc>) -> u32 {
    parse_time(time).map_or(0, |time| (now - time).num_days().max(0) as u32)
}

/// A ticket stagnates when it sits in progress without a status change for `threshold` days.
pub fn is_ticket_stale(category: Category, status_changed_at: &str, now: DateTime<Utc>, threshold: u32) -> bool {
    category == Category::InProgress && days_since(status_changed_at, now) >= threshold
}

/// Checks a custom field value against its type and returns the value to store.
/// Select options may be given by id or name; the stored form is always the id.
pub fn normalize_field_value(field: &CustomField, value: &Value) -> Result<Value, String> {
    if value.is_null() {
        return Ok(Value::Null);
    }
    let option_id = |item: &Value| -> Result<Value, String> {
        let text = item.as_str().ok_or("an option is a string")?;
        field
            .options
            .iter()
            .find(|option| option.id == text || option.name.eq_ignore_ascii_case(text))
            .map(|option| Value::String(option.id.clone()))
            .ok_or_else(|| format!("unknown option `{text}`"))
    };
    match field.field_type {
        FieldType::Text => match value.as_str() {
            Some(text) if text.chars().count() <= 1000 => Ok(Value::String(text.to_owned())),
            Some(_) => Err("1000 characters at most".into()),
            None => Err("expected a string".into()),
        },
        FieldType::LongText => match value.as_str() {
            // Counted in characters, as a description is: an accented text must not hit the limit sooner.
            Some(text) if text.chars().count() <= TEXT_MAX => Ok(Value::String(text.to_owned())),
            Some(_) => Err(format!("{TEXT_MAX} characters at most")),
            None => Err("expected a string".into()),
        },
        FieldType::Number => value
            .as_f64()
            .filter(|n| n.is_finite())
            .map(|_| value.clone())
            .ok_or("expected a number".into()),
        FieldType::Date => match value.as_str().map(str::trim) {
            Some(date) if is_valid_date(date) => Ok(Value::String(date.to_owned())),
            _ => Err("expected a date YYYY-MM-DD".into()),
        },
        FieldType::Checkbox => value.as_bool().map(Value::Bool).ok_or("expected true or false".into()),
        FieldType::Url => match value.as_str() {
            Some(url) if is_valid_url(url) => Ok(Value::String(url.trim().to_owned())),
            _ => Err("expected an http or https URL".into()),
        },
        FieldType::Select => option_id(value),
        FieldType::MultiSelect => {
            let items = value.as_array().ok_or("expected a list of options")?;
            let mut ids: Vec<Value> = Vec::new();
            for item in items {
                let id = option_id(item)?;
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            Ok(Value::Array(ids))
        }
        // Actors are resolved by the service, which knows them.
        FieldType::Actor => value
            .as_str()
            .map(|text| Value::String(text.to_owned()))
            .ok_or("expected an actor handle".into()),
    }
}

#[cfg(test)]
mod tests;
