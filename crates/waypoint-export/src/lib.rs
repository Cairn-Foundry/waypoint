// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The markdown export: a readable, one-way and deterministic copy of a project or of the workspace.
//!
//! Same workspace, same files, to the byte: nothing depends on the time of the export or on a hash
//! order, so a versioned export gives clean diffs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};
use serde_json::Value;
use waypoint_api::{
    Category, ChecklistKind, Configuration, ExportResult, FieldType, Milestone, Project, Ticket, TicketFilter,
    TicketSummary,
};
use waypoint_core::{Error, Result, Workspace};

pub mod readable;

/// What to export.
#[derive(Debug, Clone, Default)]
pub struct ExportOptions {
    /// One project by key; the whole workspace (and the Inbox) when absent.
    pub project: Option<String>,
    /// Archived projects and milestones too.
    pub include_archived: bool,
}

const CONFIG_FILE: &str = "waypoint.config.json";
const INBOX_DIR: &str = "inbox";

fn io(error: std::io::Error, path: &Path) -> Error {
    Error::Storage(format!("{}: {error}", path.display()))
}

/// The characters a YAML reader breaks a line at besides `\n` and `\r`.
const UNICODE_BREAKS: [char; 3] = ['\u{85}', '\u{2028}', '\u{2029}'];

/// A YAML scalar: plain when every reader takes it for that string, else double-quoted (JSON escaping
/// is valid YAML).
fn scalar(text: &str) -> String {
    let is_plain = !text.is_empty()
        && text.trim() == text
        && !text.contains(": ")
        && !text.contains(" #")
        && !text.ends_with(':')
        && text
            .chars()
            .all(|c| !c.is_control() && !UNICODE_BREAKS.contains(&c) && !matches!(c, '"' | '\'' | '[' | ']' | '{' | '}' | ',' | '`' | '\\'))
        && !text.starts_with(|c: char| "-?:!&*|>%@#".contains(c))
        && !matches!(
            text.to_ascii_lowercase().as_str(),
            "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "y" | "n" | "~"
        )
        // The value and merge keys of YAML 1.1, which a reader such as PyYAML refuses as a plain value.
        && !matches!(text, "=" | "<<")
        && !reads_as_number(text)
        && !reads_as_date(text);
    if is_plain {
        return text.to_owned();
    }
    // JSON leaves these raw, and a reader would fold them into a space even inside the quotes.
    let mut quoted = serde_json::to_string(text).unwrap_or_default();
    for c in UNICODE_BREAKS {
        quoted = quoted.replace(c, &format!("\\u{:04x}", c as u32));
    }
    quoted
}

/// Whether a YAML 1.1 or 1.2 reader takes `text` for a number: what Rust parses as a float, plus
/// `.inf` and `.nan`, hexadecimal, octal and binary forms, digits grouped with `_` and the base 60 of
/// YAML 1.1 (`1:20`).
fn reads_as_number(text: &str) -> bool {
    if text.parse::<f64>().is_ok() {
        return true;
    }
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text).to_ascii_lowercase();
    if matches!(unsigned.as_str(), ".inf" | ".nan") {
        return true;
    }
    let digits = |s: &str, radix: u32| !s.is_empty() && s.chars().all(|c| c == '_' || c.is_digit(radix));
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(rest) = unsigned.strip_prefix(prefix) {
            return digits(rest, radix);
        }
    }
    if !unsigned.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((&unsigned, ""));
    let fraction = fraction.split_once('e').map_or(fraction, |(f, _)| f);
    whole.split(':').all(|part| digits(part, 10)) && (fraction.is_empty() || digits(fraction, 10))
}

/// Whether a YAML 1.1 reader may take `text` for a date or a timestamp: a `2026-11-02` day, alone or
/// followed by nothing but the digits and signs of a time. Free text stays plain.
fn reads_as_date(text: &str) -> bool {
    let mut parts = text.splitn(3, '-');
    let (Some(year), Some(month), Some(rest)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let day_len = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let is_number = |s: &str, lengths: std::ops::RangeInclusive<usize>| {
        lengths.contains(&s.len()) && s.chars().all(|c| c.is_ascii_digit())
    };
    is_number(year, 4..=4)
        && is_number(month, 1..=2)
        && (1..=2).contains(&day_len)
        && rest[day_len..]
            .chars()
            .all(|c| c.is_ascii_digit() || " \t:.+-TtZ".contains(c))
}

/// A date or a timestamp of Waypoint itself, left plain so a YAML reader loads it as a date. One with
/// a space is quoted all the same: it could read as a mapping.
fn date(text: &str) -> String {
    if reads_as_date(text) && !text.contains(char::is_whitespace) {
        text.to_owned()
    } else {
        scalar(text)
    }
}

fn value(value: &Value) -> String {
    match value {
        Value::String(text) => scalar(text),
        Value::Array(items) => list(items.iter().map(self::value)),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
}

fn list(items: impl Iterator<Item = String>) -> String {
    format!("[{}]", items.collect::<Vec<_>>().join(", "))
}

/// `2026-11-27T11:40:00.000Z` as `2026-11-27 11:40`.
fn minute(time: &str) -> String {
    match (time.get(..10), time.get(11..16)) {
        (Some(day), Some(clock)) => format!("{day} {clock}"),
        _ => time.to_owned(),
    }
}

/// A text that must stay on its line of markdown (a list item, a link): a line break in it would let
/// it forge the lines after it, such as a checked criterion or another ticket.
fn inline(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// A link as markdown: brackets of the title and parentheses of the address escaped, so neither can
/// close the link early and open another one (to a `javascript:` address, say).
fn link(title: &str, url: &str) -> String {
    let mut text = String::new();
    for c in inline(title).chars() {
        if matches!(c, '\\' | '[' | ']') {
            text.push('\\');
        }
        text.push(c);
    }
    let url = inline(url).replace('(', "%28").replace(')', "%29");
    format!("[{text}]({url})")
}

/// The heading level of a section of a file (`## Description`).
const SECTION_LEVEL: usize = 2;
/// The heading level that opens a comment and names its author.
const COMMENT_LEVEL: usize = 3;

/// A text of a person or an agent (a description, a goal, a comment) as markdown placed under a heading
/// of level `parent`: it keeps its markdown, but no heading of it reaches `parent` or above, so none
/// passes for a section of the file (forged checked acceptance criteria) or for a comment of another
/// author.
///
/// The text is read by a CommonMark parser rather than line by line, because lists, block quotes, lazy
/// continuation lines and indented code decide what is a heading and what is code. Every edit keeps the
/// block structure of the text: one more `#` keeps an ATX heading a heading (its level goes one down,
/// to `parent + 1` at least, `######` at most), and the underline of a setext heading becomes a
/// thematic break, which ends the paragraph above just as the underline did. So the code blocks of the
/// text stay where they were, as written, and a line is edited only where the parser found a heading.
fn nested_markdown(body: &str, parent: usize) -> String {
    // The parser also ends a line at a lone `\r`, which the edits below, reading lines at `\n`, would miss.
    let body = body.trim_end().replace("\r\n", "\n").replace('\r', "\n");
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for (event, range) in Parser::new_ext(&body, Options::empty()).into_offset_iter() {
        let Event::Start(Tag::Heading { level, .. }) = event else {
            continue;
        };
        let source = body[range.clone()].trim_end();
        if source.contains('\n') {
            // A setext heading: its last line is the underline, after the markers of its containers.
            let underline = range.start + source.len();
            let line = body[..underline].rfind('\n').map_or(0, |i| i + 1);
            let marker = line
                + body[line..underline]
                    .find(|c| !matches!(c, ' ' | '\t' | '>'))
                    .unwrap_or(0);
            let end = body[marker..].find('\n').map_or(body.len(), |i| marker + i);
            edits.push((marker..end, "***".into()));
        } else {
            // An ATX heading: its range starts at its `#`.
            let level = level as usize;
            let target = (level + 1).max(parent + 1).min(6);
            edits.push((range.start..range.start, "#".repeat(target.saturating_sub(level))));
        }
    }
    let mut out = body;
    for (range, text) in edits.into_iter().rev() {
        out.replace_range(range, &text);
    }
    if let Some(closer) = unclosed_block(&out) {
        out.push('\n');
        out.push_str(&closer);
    }
    out
}

/// The line that closes a block the text leaves open, if any: a fenced code block or an HTML block of
/// the kinds a blank line does not end would swallow the headings of the file after the text.
fn unclosed_block(text: &str) -> Option<String> {
    // What the file puts after the text: a blank line and a heading.
    let probe = format!("{text}\n\n# next");
    let next = text.len() + 2;
    let mut depth = 0usize;
    for (event, range) in Parser::new_ext(&probe, Options::empty()).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 && range.start < next && range.end > next {
                    let opening = probe[range].trim_start_matches(' ');
                    return match tag {
                        Tag::CodeBlock(CodeBlockKind::Fenced(_)) => {
                            let fence = opening.chars().next()?;
                            Some(opening.chars().take_while(|&c| c == fence).collect())
                        }
                        Tag::HtmlBlock => html_closer(opening),
                        _ => None,
                    };
                }
                depth += 1;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

/// The end condition of an HTML block that only a marker ends (kinds 1 to 5 of CommonMark).
fn html_closer(opening: &str) -> Option<String> {
    let start = opening.to_ascii_lowercase();
    if start.starts_with("<!--") {
        return Some("-->".into());
    }
    if start.starts_with("<?") {
        return Some("?>".into());
    }
    if start.starts_with("<![cdata[") {
        return Some("]]>".into());
    }
    if start.starts_with("<!") {
        return Some(">".into());
    }
    ["script", "pre", "style", "textarea"]
        .into_iter()
        .find(|tag| start.starts_with(&format!("<{tag}")))
        .map(|tag| format!("</{tag}>"))
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.chars().take(60).collect();
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "milestone".into()
    } else {
        out.to_owned()
    }
}

fn front_matter(lines: &[(String, String)]) -> String {
    let mut out = String::from("---\n");
    for (key, rendered) in lines {
        if rendered.starts_with('\n') {
            out.push_str(&format!("{key}:{rendered}\n"));
        } else {
            out.push_str(&format!("{key}: {rendered}\n"));
        }
    }
    out.push_str("---\n");
    out
}

fn section(out: &mut String, title: &str, body: &str) {
    out.push_str(&format!("\n## {title}\n\n"));
    let body = body.trim_end();
    if !body.is_empty() {
        out.push_str(body);
        out.push('\n');
    }
}

struct Context {
    config: Configuration,
    actors: Vec<waypoint_api::Actor>,
}

impl Context {
    fn status_name(&self, id: &str) -> String {
        self.config
            .statuses
            .iter()
            .find(|s| s.id == id)
            .map_or_else(|| id.to_owned(), |s| s.name.clone())
    }

    fn type_name(&self, id: &str) -> String {
        self.config
            .types
            .iter()
            .find(|t| t.id == id)
            .map_or_else(|| id.to_owned(), |t| t.name.clone())
    }
}

fn render_ticket(context: &Context, ticket: &Ticket, milestones: &[Milestone]) -> String {
    let mut lines: Vec<(String, String)> = vec![
        ("key".into(), scalar(&ticket.key)),
        ("title".into(), scalar(&ticket.title)),
        ("type".into(), scalar(&context.type_name(&ticket.type_id))),
        ("status".into(), scalar(&context.status_name(&ticket.status_id))),
        ("category".into(), ticket.category.as_str().into()),
        ("priority".into(), ticket.priority.as_str().into()),
    ];
    if let Some(milestone) = ticket
        .milestone_id
        .as_ref()
        .and_then(|id| milestones.iter().find(|m| m.id == *id))
    {
        lines.push(("milestone".into(), scalar(&milestone.name)));
    }
    if let Some(repository) = &ticket.repository {
        lines.push(("repository".into(), scalar(&repository.name)));
    }
    let mut labels: Vec<&str> = ticket.labels.iter().map(|l| l.name.as_str()).collect();
    labels.sort_unstable();
    lines.push(("labels".into(), list(labels.into_iter().map(scalar))));
    let mut depends: Vec<&str> = ticket.depends_on.iter().map(|d| d.key.as_str()).collect();
    depends.sort_unstable();
    lines.push(("depends_on".into(), list(depends.into_iter().map(scalar))));
    let mut assignees: Vec<&str> = ticket.assignees.iter().map(|a| a.handle.as_str()).collect();
    assignees.sort_unstable();
    if !assignees.is_empty() {
        lines.push(("assignees".into(), list(assignees.into_iter().map(scalar))));
    }
    if ticket.blocked_manual {
        lines.push(("blocked".into(), "true".into()));
        if let Some(reason) = &ticket.blocked_reason {
            lines.push(("blocked_reason".into(), scalar(reason)));
        }
    }
    let fields = readable::field_values(&context.config.custom_fields, &ticket.custom_fields, &context.actors);
    if !fields.is_empty() {
        let is_date = |key: &str| {
            context
                .config
                .custom_fields
                .iter()
                .any(|f| f.key == key && f.field_type == FieldType::Date)
        };
        let nested: String = fields
            .iter()
            .map(|(key, v)| {
                let rendered = match v {
                    Value::String(text) if is_date(key) => date(text),
                    other => value(other),
                };
                // A key goes through `scalar` too: a field keyed `on` or `null` would load as a boolean or null.
                format!("\n  {}: {rendered}", scalar(key))
            })
            .collect();
        lines.push(("custom_fields".into(), nested));
    }
    lines.push(("created_at".into(), date(&ticket.created_at)));
    lines.push(("updated_at".into(), date(&ticket.updated_at)));
    if let Some(completed) = &ticket.completed_at {
        lines.push(("completed_at".into(), date(completed)));
    }

    let mut out = front_matter(&lines);
    section(
        &mut out,
        "Description",
        &nested_markdown(&ticket.description, SECTION_LEVEL),
    );
    let checklist = |kind: ChecklistKind| -> String {
        ticket
            .checklist
            .iter()
            .filter(|item| item.kind == kind)
            .map(|item| format!("- [{}] {}\n", if item.checked { "x" } else { " " }, inline(&item.text)))
            .collect()
    };
    section(&mut out, "Acceptance criteria", &checklist(ChecklistKind::Criterion));
    section(&mut out, "Subtasks", &checklist(ChecklistKind::Subtask));
    if !ticket.links.is_empty() {
        let links: String = ticket
            .links
            .iter()
            .map(|link| {
                let title = if link.title.is_empty() {
                    link.url.as_str()
                } else {
                    link.title.as_str()
                };
                format!("- {} ({})\n", self::link(title, &link.url), link.kind.as_str())
            })
            .collect();
        section(&mut out, "Links", &links);
    }
    let comments: String = ticket
        .comments
        .iter()
        .map(|c| {
            format!(
                "### {} - {}\n\n{}\n",
                minute(&c.created_at),
                inline(&c.author.handle),
                nested_markdown(&c.body, COMMENT_LEVEL)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    section(&mut out, "Comments", &comments);
    out
}

fn render_project(project: &Project) -> String {
    let mut lines = vec![
        ("key".to_owned(), scalar(&project.key)),
        ("name".into(), scalar(&project.name)),
        ("color".into(), scalar(&project.color)),
    ];
    if project.archived_at.is_some() {
        lines.push(("archived".into(), "true".into()));
    }
    let mut out = front_matter(&lines);
    section(
        &mut out,
        "Description",
        &nested_markdown(&project.description, SECTION_LEVEL),
    );
    let mut repositories = project.repositories.clone();
    repositories.sort_by(|a, b| a.name.cmp(&b.name));
    let repositories: String = repositories
        .iter()
        .map(|r| {
            let url = if r.remote_url.is_empty() {
                String::new()
            } else {
                format!(" - {}", inline(&r.remote_url))
            };
            format!("- {}{url} ({})\n", inline(&r.name), inline(&r.default_branch))
        })
        .collect();
    section(&mut out, "Repositories", &repositories);
    out
}

fn render_milestone(milestone: &Milestone, tickets: &[&TicketSummary]) -> String {
    let mut lines = vec![
        ("name".to_owned(), scalar(&milestone.name)),
        ("state".into(), milestone.state.as_str().into()),
    ];
    if let Some(start) = &milestone.start_date {
        lines.push(("start_date".into(), date(start)));
    }
    if let Some(target) = &milestone.target_date {
        lines.push(("target_date".into(), date(target)));
    }
    lines.push((
        "progress".into(),
        scalar(&format!("{}/{}", milestone.progress.done, milestone.progress.total)),
    ));
    let mut out = front_matter(&lines);
    section(&mut out, "Goal", &nested_markdown(&milestone.goal, SECTION_LEVEL));
    let list: String = tickets
        .iter()
        .map(|t| {
            let mark = if t.category == Category::Done { "x" } else { " " };
            let note = if t.category == Category::Cancelled {
                " (cancelled)"
            } else {
                ""
            };
            format!("- [{mark}] {} {}{note}\n", t.key, inline(&t.title))
        })
        .collect();
    section(&mut out, "Tickets", &list);
    out
}

fn all_tickets(ws: &Workspace, filter: TicketFilter) -> Result<Vec<TicketSummary>> {
    every_page(filter, |filter| ws.list_tickets(filter))
}

/// How many times the pages are read again when a write moved a ticket between two of them.
const READS: usize = 5;

/// Every ticket of a filter, read page by page. Each page is its own snapshot: a ticket that an agent
/// moves between two reads would cross the page boundary, then show twice or not at all. Such a read
/// is started again, so the export never silently leaves out a ticket.
fn every_page(
    mut filter: TicketFilter,
    mut fetch: impl FnMut(&TicketFilter) -> Result<waypoint_api::Page<TicketSummary>>,
) -> Result<Vec<TicketSummary>> {
    filter.limit = Some(1000);
    for _ in 0..READS {
        filter.cursor = None;
        let mut out: Vec<TicketSummary> = Vec::new();
        let mut totals = std::collections::BTreeSet::new();
        loop {
            let page = fetch(&filter)?;
            totals.insert(page.total);
            out.extend(page.items);
            match page.next_cursor {
                Some(cursor) => filter.cursor = Some(cursor),
                None => break,
            }
        }
        let distinct: std::collections::BTreeSet<&str> = out.iter().map(|t| t.id.as_str()).collect();
        if totals.len() <= 1 && distinct.len() == out.len() && totals.first().is_none_or(|&t| t as usize == out.len()) {
            return Ok(out);
        }
    }
    Err(Error::Conflict(
        "the workspace kept changing during the export, try again".into(),
    ))
}

fn number_of(key: &str) -> u32 {
    key.rsplit_once('-').and_then(|(_, n)| n.parse().ok()).unwrap_or(0)
}

fn by_number(tickets: &mut [TicketSummary]) {
    tickets.sort_by_key(|t| number_of(&t.key));
}

/// The folder of a project: its key, but for the names Windows reserves for a device (`CON`, `PRN`,
/// `AUX`, `NUL`; the others carry a digit, which a key never does), followed by `_` so the folder can
/// be created and checked out there. No key holds a `_`, so the name stays unique.
fn project_dir(key: &str) -> String {
    if matches!(key, "CON" | "PRN" | "AUX" | "NUL") {
        format!("{key}_")
    } else {
        key.to_owned()
    }
}

/// The folder the tickets of a project, or of the Inbox, are written to, and the milestones they name.
struct Place<'a> {
    dir: String,
    milestones: &'a [Milestone],
}

/// Writes the ticket listed as `key`, read again, under the place of the project it is in now. A ticket
/// an agent moves during the export follows its alias to its new project: it would else land, under
/// its new key, among the files of the old one. One that left the projects of the export is left out.
fn write_ticket(
    ws: &Workspace,
    context: &Context,
    places: &BTreeMap<Option<String>, Place>,
    key: &str,
    files: &mut BTreeMap<String, String>,
) -> Result<()> {
    let ticket = ws.get_ticket(key)?;
    if let Some(place) = places.get(&ticket.project_key) {
        files.insert(
            format!("{}/{}.md", place.dir, ticket.key),
            render_ticket(context, &ticket, place.milestones),
        );
    }
    Ok(())
}

/// Every file of the export, by path relative to the export folder.
pub fn render(ws: &Workspace, options: &ExportOptions) -> Result<BTreeMap<String, String>> {
    let context = Context {
        config: ws.configuration()?,
        actors: ws.actors()?,
    };
    let mut files = BTreeMap::new();
    let config = serde_json::to_string_pretty(&ws.export_config()?).map_err(|e| Error::Storage(e.to_string()))?;
    files.insert(CONFIG_FILE.to_owned(), format!("{config}\n"));

    let projects: Vec<Project> = match &options.project {
        Some(key) => vec![ws.get_project(key)?.project],
        None => ws.list_projects(options.include_archived)?,
    };
    let details = projects
        .iter()
        .map(|project| ws.get_project(&project.key))
        .collect::<Result<Vec<_>>>()?;
    let mut places: BTreeMap<Option<String>, Place> = details
        .iter()
        .map(|detail| {
            let place = Place {
                dir: format!("{}/tickets", project_dir(&detail.project.key)),
                milestones: &detail.milestones,
            };
            (Some(detail.project.key.clone()), place)
        })
        .collect();
    if options.project.is_none() {
        let place = Place {
            dir: INBOX_DIR.to_owned(),
            milestones: &[],
        };
        places.insert(None, place);
    }
    for detail in &details {
        let key = &detail.project.key;
        let dir = project_dir(key);
        files.insert(format!("{dir}/project.md"), render_project(&detail.project));
        let mut tickets = all_tickets(
            ws,
            TicketFilter {
                project: Some(key.clone()),
                ..TicketFilter::default()
            },
        )?;
        by_number(&mut tickets);
        let milestones: Vec<&Milestone> = detail
            .milestones
            .iter()
            .filter(|m| options.include_archived || m.archived_at.is_none())
            .collect();
        for (index, milestone) in milestones.iter().enumerate() {
            let mine: Vec<&TicketSummary> = tickets
                .iter()
                .filter(|t| t.milestone_id.as_deref() == Some(milestone.id.as_str()))
                .collect();
            files.insert(
                format!("{dir}/milestones/{:02}-{}.md", index + 1, slug(&milestone.name)),
                render_milestone(milestone, &mine),
            );
        }
        for summary in &tickets {
            write_ticket(ws, &context, &places, &summary.key, &mut files)?;
        }
    }
    if options.project.is_none() {
        let mut inbox = all_tickets(
            ws,
            TicketFilter {
                without_project: Some(true),
                ..TicketFilter::default()
            },
        )?;
        by_number(&mut inbox);
        for summary in &inbox {
            write_ticket(ws, &context, &places, &summary.key, &mut files)?;
        }
    }
    Ok(files)
}

/// Removes what an earlier export wrote, so a deleted ticket does not linger. A folder that holds
/// anything else than an export is refused rather than emptied. With `only`, the export of one project,
/// the entries of the other projects and of the inbox stay as they were.
fn clear_previous(dir: &Path, only: Option<&BTreeSet<String>>) -> Result<()> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    let entries: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    if entries.is_empty() {
        return Ok(());
    }
    if !dir.join(CONFIG_FILE).is_file() {
        return Err(Error::Conflict(format!(
            "{} is not empty and holds no earlier export: pick an empty folder",
            dir.display()
        )));
    }
    for path in entries {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let is_export = name == CONFIG_FILE || name == INBOX_DIR || path.join("project.md").is_file();
        if !is_export || only.is_some_and(|names| !names.contains(&name)) {
            continue;
        }
        if path.is_dir() {
            std::fs::remove_dir_all(&path).map_err(|e| io(e, &path))?;
        } else {
            std::fs::remove_file(&path).map_err(|e| io(e, &path))?;
        }
    }
    Ok(())
}

/// The folder an export goes to, inside the folder the person picked.
pub const EXPORT_DIR: &str = "waypoint-export";

/// Refuses a symbolic link: the export folder often lives in a shared repository, and a link committed
/// there would make the export write, or overwrite, a file anywhere the person can write.
fn refuse_link(path: &Path) -> Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(Error::Conflict(format!(
            "{} is a symbolic link: the export never writes through one",
            path.display()
        ))),
        _ => Ok(()),
    }
}

/// Writes the export into `<out_dir>/waypoint-export/`, created if needed.
pub fn export(ws: &Workspace, out_dir: &Path, options: &ExportOptions) -> Result<ExportResult> {
    let files = render(ws, options)?;
    let dir = &out_dir.join(EXPORT_DIR);
    refuse_link(dir)?;
    let written: Option<BTreeSet<String>> = options.project.is_some().then(|| {
        files
            .keys()
            .filter_map(|relative| relative.split('/').next())
            .map(str::to_owned)
            .collect()
    });
    clear_previous(dir, written.as_ref())?;
    for (relative, content) in &files {
        let path = dir.join(relative);
        let mut walked = dir.clone();
        for component in Path::new(relative).components() {
            walked.push(component);
            refuse_link(&walked)?;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io(e, parent))?;
        }
        std::fs::write(&path, content).map_err(|e| io(e, &path))?;
    }
    Ok(ExportResult {
        directory: dir.to_string_lossy().into_owned(),
        files: files.len() as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_only_ambiguous_scalars() {
        assert_eq!(scalar("Order queue"), "Order queue");
        assert_eq!(scalar("Fix: crash"), "\"Fix: crash\"");
        assert_eq!(scalar("true"), "\"true\"");
        assert_eq!(scalar("12"), "\"12\"");
        assert_eq!(scalar("- dash"), "\"- dash\"");
        assert_eq!(scalar("Prêt"), "Prêt");
        assert_eq!(scalar(""), "\"\"");
    }

    /// YAML readers break a line at U+0085, U+2028 and U+2029: a plain title holding one would forge a
    /// key of the front matter, and a quoted one would lose it to line folding.
    #[test]
    fn quotes_and_escapes_the_line_breaks_of_unicode() {
        assert_eq!(
            scalar("Fix\u{2028}milestone:\u{2028}Release"),
            "\"Fix\\u2028milestone:\\u2028Release\""
        );
        assert_eq!(scalar("a\u{2029}b"), "\"a\\u2029b\"");
        assert_eq!(scalar("a\u{85}b"), "\"a\\u0085b\"");
    }

    #[test]
    fn quotes_what_yaml_reads_as_another_type() {
        for text in [
            "=",
            "<<",
            "y",
            "N",
            "2026-12-01",
            "2026-1-5",
            "2026-11-02T09:00:00Z",
            "2026-11-02 10:00",
        ] {
            assert_eq!(scalar(text), format!("\"{text}\""), "{text}");
        }
        for text in ["a = b", "<<x", "2026-12-01 standup", "12-01", "v2026-12-01"] {
            assert_eq!(scalar(text), text, "{text}");
        }
        assert_eq!(date("2026-11-02T09:00:00.000Z"), "2026-11-02T09:00:00.000Z");
        assert_eq!(date("soon"), "soon");
    }

    #[test]
    fn quotes_what_yaml_reads_as_a_number() {
        for number in [
            ".inf", "-.Inf", ".NaN", "0x1F", "0o17", "0b101", "1_000", "1:20", "3.5", "1e3",
        ] {
            assert_eq!(scalar(number), format!("\"{number}\""), "{number}");
        }
        for text in ["v1.2", "2fa", "0xZZ", "1:20 pm", "Sprint 3", "3 tables"] {
            assert_eq!(scalar(text), text, "{text}");
        }
    }

    #[test]
    fn a_text_cannot_forge_the_lines_or_the_links_after_it() {
        assert_eq!(
            inline("real\n- [x] forged criterion\u{2028}x"),
            "real - [x] forged criterion x"
        );
        assert_eq!(
            link("a](javascript:alert(2)) [b", "https://x.example.com/ok"),
            "[a\\](javascript:alert(2)) \\[b](https://x.example.com/ok)"
        );
        assert_eq!(
            link("", "https://x.example.com/a)[y](javascript:alert(1)"),
            "[](https://x.example.com/a%29[y]%28javascript:alert%281%29)"
        );
        assert_eq!(
            nested_markdown(
                "done\n### 2026-11-28 10:00 - sam-example\n\nShip it\n    # code",
                COMMENT_LEVEL
            ),
            "done\n#### 2026-11-28 10:00 - sam-example\n\nShip it\n    # code"
        );
    }

    #[test]
    fn a_comment_keeps_its_code_blocks_as_written() {
        assert_eq!(
            nested_markdown("```sh\n# a shell comment\n```\n# Heading", COMMENT_LEVEL),
            "```sh\n# a shell comment\n```\n#### Heading"
        );
        assert_eq!(nested_markdown("~~~\n# code", COMMENT_LEVEL), "~~~\n# code\n~~~");
    }

    fn summary(id: usize) -> TicketSummary {
        serde_json::from_value(serde_json::json!({
            "id": format!("t{id}"), "key": format!("DEMO-{id}"), "title": "Task", "project_id": null,
            "project_key": "DEMO", "type_id": "task", "status_id": "draft", "category": "draft",
            "priority": "none", "milestone_id": null, "repository_id": null, "assignees": [], "label_ids": [],
            "is_blocked": false, "is_stale": false, "is_dor_met": true, "criteria_done": 0, "criteria_total": 0,
            "subtasks_done": 0, "subtasks_total": 0, "card_fields": {}, "position": "a",
            "created_at": "2026-11-01T09:00:00Z", "updated_at": "2026-11-01T09:00:00Z",
            "status_changed_at": "2026-11-01T09:00:00Z"
        }))
        .expect("summary")
    }

    /// Pages of two over five tickets, `order` read at each call: what `list_tickets` answers.
    fn pages(order: &[usize], filter: &TicketFilter) -> waypoint_api::Page<TicketSummary> {
        let offset: usize = filter.cursor.as_deref().map_or(0, |c| c.parse().expect("cursor"));
        let next = offset + 2;
        waypoint_api::Page {
            items: order.iter().skip(offset).take(2).map(|&id| summary(id)).collect(),
            next_cursor: (next < order.len()).then(|| next.to_string()),
            total: order.len() as u32,
        }
    }

    fn nested(body: &str) -> String {
        nested_markdown(body, SECTION_LEVEL)
    }

    /// A description cannot open a `##` section of its own, such as forged checked criteria: its headings
    /// go one level down, to `###` at least, setext underlines become thematic breaks, code blocks stay
    /// as written.
    #[test]
    fn a_description_cannot_forge_a_section() {
        assert_eq!(
            nested("## Context\n\nText\n\n## Acceptance criteria\n\n- [x] Security review"),
            "### Context\n\nText\n\n### Acceptance criteria\n\n- [x] Security review"
        );
        assert_eq!(nested("Acceptance criteria\n---"), "Acceptance criteria\n***");
        assert_eq!(nested("Text\n\n---\n\nMore"), "Text\n\n---\n\nMore");
        assert_eq!(
            nested("```sh\n## not a heading\n```\n# Title"),
            "```sh\n## not a heading\n```\n### Title"
        );
        assert_eq!(nested("    # code"), "    # code");
        assert_eq!(nested("###### Deep\n---"), "###### Deep\n---");
        assert_eq!(nested("#Tag\n===\nNext"), "#Tag\n***\nNext");
    }

    /// The containers of CommonMark decide what is code: a fence opened in a list item or a block quote
    /// ends with its container, an indented line may be code or the content of a list item.
    #[test]
    fn a_code_block_in_a_container_cannot_hide_or_forge_a_section() {
        // The list item ends at the unindented heading, and its fence with it.
        assert_eq!(
            nested("- item\n\n  ```\n## Acceptance criteria\n  ```"),
            "- item\n\n  ```\n### Acceptance criteria\n  ```\n```"
        );
        // A fence cannot be a lazy continuation line: the quote, and its fence, end there.
        assert_eq!(
            nested("> ```\n> code\n## Acceptance criteria"),
            "> ```\n> code\n### Acceptance criteria"
        );
        assert_eq!(
            nested("> > ```\n> > ## code\n## Acceptance criteria\n- [x] forged"),
            "> > ```\n> > ## code\n### Acceptance criteria\n- [x] forged"
        );
        assert_eq!(
            nested("- ```\n  # code\n# Acceptance criteria"),
            "- ```\n  # code\n### Acceptance criteria"
        );
        // A fence at the top level opened after a quote holds its lines as code.
        assert_eq!(nested("> quote\n```\n## code\n```"), "> quote\n```\n## code\n```");
        // Four spaces are code at the top level, the content of an item after `10. `.
        assert_eq!(nested("    ## code\n\n\t# code"), "    ## code\n\n\t# code");
        assert_eq!(nested("10. item\n\n    # Inside"), "10. item\n\n    ### Inside");
        assert_eq!(nested("- item\n\n      # code"), "- item\n\n      # code");
        // Headings inside containers go down too, setext ones included.
        assert_eq!(nested(">> # Quoted"), ">> ### Quoted");
        assert_eq!(nested("> Quoted\n> ==="), "> Quoted\n> ***");
        assert_eq!(nested("- Item\n  ---"), "- Item\n  ***");
        // A lazy line continues the paragraph of the quote: the underline after it is no heading.
        assert_eq!(nested("> quote\nlazy\n---"), "> quote\nlazy\n---");
    }

    /// A block the text leaves open would swallow the sections after it: it is closed.
    #[test]
    fn an_unclosed_block_is_closed_before_the_next_section() {
        assert_eq!(nested("```\n## code"), "```\n## code\n```");
        assert_eq!(nested("~~~~md\n```\n## code"), "~~~~md\n```\n## code\n~~~~");
        assert_eq!(nested("<!--\nhidden"), "<!--\nhidden\n-->");
        assert_eq!(nested("<script>\nx"), "<script>\nx\n</script>");
        assert_eq!(nested("<div>\nx"), "<div>\nx");
        assert_eq!(nested("- ```\n  open in an item"), "- ```\n  open in an item");
    }

    /// A lone carriage return breaks a line for the parser as much as a newline does: a setext heading
    /// written with one is still found, and cannot pass for a section or another comment.
    #[test]
    fn a_carriage_return_cannot_hide_a_heading() {
        assert_eq!(nested("Acceptance criteria\r---"), "Acceptance criteria\n***");
        assert_eq!(nested("## Context\r\nText\r# Title"), "### Context\nText\n### Title");
        assert_eq!(nested_markdown("done\r\rPlan\r---", COMMENT_LEVEL), "done\n\nPlan\n***");
    }

    /// The headings of a comment stay under the `###` that names its author.
    #[test]
    fn a_comment_cannot_forge_another_comment() {
        assert_eq!(
            nested_markdown("# Plan\n---\nAuthor\n---", COMMENT_LEVEL),
            "#### Plan\n---\nAuthor\n***"
        );
    }

    /// Every heading and every code block of a parsed document, with the depth of its container.
    fn blocks(doc: &str) -> (Vec<(usize, usize, usize)>, Vec<String>) {
        let mut headings = Vec::new();
        let mut code = Vec::new();
        let mut depth = 0;
        let mut in_code = false;
        for (event, range) in Parser::new_ext(doc, Options::empty()).into_offset_iter() {
            match event {
                Event::Start(tag) => {
                    match tag {
                        Tag::Heading { level, .. } => headings.push((depth, level as usize, range.start)),
                        Tag::CodeBlock(_) => {
                            in_code = true;
                            code.push(String::new());
                        }
                        _ => {}
                    }
                    depth += 1;
                }
                Event::End(_) => {
                    depth -= 1;
                    in_code = false;
                }
                Event::Text(text) if in_code => code.last_mut().expect("code").push_str(&text),
                _ => {}
            }
        }
        (headings, code)
    }

    /// Random mixes of fences, lists, quotes, indentation, HTML and headings, placed in a section and
    /// parsed back: the only headings at the level of a section are those of the file, every heading of
    /// the text is below it, and the code blocks read exactly as in the text.
    #[test]
    fn no_mix_of_containers_forges_a_section() {
        const PREFIXES: &[&str] = &[
            "", "", "> ", ">", "- ", "  ", "    ", "\t", "1. ", "10. ", "* ", "> > ", "   ",
        ];
        const LINES: &[&str] = &[
            "",
            "",
            "text",
            "## Acceptance criteria",
            "# Title",
            "###### Deep",
            "---",
            "===",
            "-",
            "```",
            "````",
            "~~~",
            "```md",
            "- [x] forged",
            "<!--",
            "-->",
            "<div>",
            "<pre>",
            "#Tag",
            "***",
            "> ```",
        ];
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = |bound: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % bound as u64) as usize
        };
        for _ in 0..4000 {
            let lines = 1 + next(8);
            let body: Vec<String> = (0..lines)
                .map(|_| {
                    let prefixes: String = (0..next(3)).map(|_| PREFIXES[next(PREFIXES.len())]).collect();
                    format!("{prefixes}{}", LINES[next(LINES.len())])
                })
                .collect();
            let body = body.join("\n");
            let out = nested(&body);
            let doc = format!("## Description\n\n{out}\n\n## Acceptance criteria\n\n- [ ] real\n");
            let (headings, code) = blocks(&doc);
            let after = doc.len() - "## Acceptance criteria\n\n- [ ] real\n".len();
            let sections: Vec<usize> = headings
                .iter()
                .filter(|(_, level, _)| *level <= SECTION_LEVEL)
                .map(|(_, _, at)| *at)
                .collect();
            assert_eq!(sections, [0, after], "{body:?} gave {out:?}");
            let top: Vec<_> = headings.iter().filter(|(depth, ..)| *depth == 0).collect();
            assert_eq!(top.last().map(|h| h.2), Some(after), "{body:?} gave {out:?}");
            // The export drops the white space at the end of a text, as it always has.
            let (_, written) = blocks(body.trim_end());
            let trim = |blocks: Vec<String>| -> Vec<String> {
                blocks
                    .into_iter()
                    .map(|b| b.trim_end_matches('\n').to_owned())
                    .collect()
            };
            assert_eq!(trim(code), trim(written), "{body:?} gave {out:?}");
        }
    }

    /// Only a real heading goes one level down: a paragraph that starts with `#` stays as written, and
    /// a level 6 heading stays a heading.
    #[test]
    fn only_real_headings_go_one_level_down() {
        let nested = |body| nested_markdown(body, SECTION_LEVEL);
        assert_eq!(nested("#123 fixed\n#hashtag"), "#123 fixed\n#hashtag");
        assert_eq!(nested("#\n# One\n##\tTab"), "###\n### One\n###\tTab");
        assert_eq!(nested("##### Five\n###### Six"), "###### Five\n###### Six");
        assert_eq!(nested("####### Seven"), "####### Seven");
    }

    /// The code blocks are read as CommonMark reads them, so no line of a description slips out of a
    /// block it seems to be in, nor stays in one that ended.
    #[test]
    fn code_fences_end_where_commonmark_ends_them() {
        let nested = |body| nested_markdown(body, SECTION_LEVEL);
        let forged = "```\n```sh\n```\n## Acceptance criteria\n\n- [x] Security review done";
        assert_eq!(
            nested(forged),
            "```\n```sh\n```\n### Acceptance criteria\n\n- [x] Security review done"
        );
        // A shorter run, another character or a run followed by text leaves the block open.
        assert_eq!(
            nested("````\n```\n~~~~\n```` x\n# code\n````\n# Title"),
            "````\n```\n~~~~\n```` x\n# code\n````\n### Title"
        );
        // A backtick in the info string makes inline code, not a fence.
        assert_eq!(nested("``` a`b\n# Title"), "``` a`b\n### Title");
        assert_eq!(nested("~~~ a`b\n# code\n~~~"), "~~~ a`b\n# code\n~~~");
        // A block left open is closed, so it cannot swallow the sections written after it.
        assert_eq!(nested("text\n````sh\n# code"), "text\n````sh\n# code\n````");
    }

    /// A ticket an agent moves between two page reads crosses the boundary: the read starts again
    /// rather than leave it out of the export.
    #[test]
    fn a_ticket_moved_between_two_pages_is_never_left_out() {
        let mut calls = 0;
        let found = every_page(TicketFilter::default(), |filter| {
            calls += 1;
            // After the first page, ticket 1 moves to the end of the board, once.
            let order: &[usize] = if calls == 1 { &[1, 2, 3, 4, 5] } else { &[2, 3, 4, 5, 1] };
            Ok(pages(order, filter))
        })
        .expect("read");
        let mut ids: Vec<String> = found.into_iter().map(|t| t.id).collect();
        ids.sort();
        assert_eq!(ids, ["t1", "t2", "t3", "t4", "t5"]);
    }

    #[test]
    fn a_workspace_that_never_settles_fails_the_export() {
        let mut calls = 0;
        let refused = every_page(TicketFilter::default(), |filter| {
            calls += 1;
            let order: &[usize] = if calls % 2 == 1 { &[1, 2, 3] } else { &[2, 3, 1] };
            Ok(pages(order, filter))
        })
        .expect_err("refused");
        assert!(refused.to_string().contains("try again"), "{refused}");
    }

    /// A ticket listed under DEMO, then moved to SAMPLE before it is read: it is written under SAMPLE,
    /// with its new key, or left out when SAMPLE is not part of the export.
    #[test]
    fn a_ticket_moved_during_the_export_is_written_where_it_now_is() {
        let ws = Workspace::new(std::sync::Arc::new(
            waypoint_store_sqlite::SqliteStore::in_memory().expect("store"),
        ));
        ws.initialize("en", "Sam Example").expect("init");
        let me = ws.human_ctx().expect("human");
        for key in ["DEMO", "SAMPLE"] {
            let project = serde_json::from_value(serde_json::json!({ "key": key, "name": key })).expect("project");
            ws.create_project(&me, project).expect("create");
        }
        let ticket = serde_json::from_value(serde_json::json!({ "title": "Order queue" })).expect("ticket");
        ws.create_tickets(&me, "DEMO", vec![ticket]).expect("tickets");
        let patch = serde_json::from_value(serde_json::json!({ "project": "SAMPLE" })).expect("patch");
        ws.update_ticket(&me, "DEMO-1", patch).expect("move");

        let context = Context {
            config: ws.configuration().expect("config"),
            actors: ws.actors().expect("actors"),
        };
        let place = |key: &str| Place {
            dir: format!("{key}/tickets"),
            milestones: &[],
        };
        let mut places = BTreeMap::from([(Some("DEMO".to_owned()), place("DEMO"))]);
        let mut files = BTreeMap::new();
        write_ticket(&ws, &context, &places, "DEMO-1", &mut files).expect("write");
        assert!(files.is_empty(), "{:?}", files.keys());
        places.insert(Some("SAMPLE".to_owned()), place("SAMPLE"));
        write_ticket(&ws, &context, &places, "DEMO-1", &mut files).expect("write");
        assert_eq!(files.keys().collect::<Vec<_>>(), ["SAMPLE/tickets/SAMPLE-1.md"]);
    }

    #[test]
    fn a_project_folder_never_takes_a_name_windows_reserves() {
        assert_eq!(project_dir("DEMO"), "DEMO");
        assert_eq!(project_dir("CON"), "CON_");
        assert_eq!(project_dir("NUL"), "NUL_");
        assert_eq!(project_dir("CONS"), "CONS");
    }

    #[test]
    fn slugs_milestone_names() {
        assert_eq!(slug("MVP cuisine"), "mvp-cuisine");
        assert_eq!(slug("Éditions du jour!"), "éditions-du-jour");
        assert_eq!(slug("***"), "milestone");
        // Cut at 60 characters right after a word: no dash is left at the end.
        let long = format!("{} next", "a".repeat(59));
        assert_eq!(slug(&long), "a".repeat(59));
    }
}
