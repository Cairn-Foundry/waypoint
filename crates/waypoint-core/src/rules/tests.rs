// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashMap;

use serde_json::json;
use waypoint_api::{CustomField, DorRule, DorSettings, FieldType, Link, LinkKind, SelectOption};

use super::*;

fn field(key: &str, field_type: FieldType, required: bool) -> CustomField {
    CustomField {
        id: format!("f-{key}"),
        key: key.into(),
        name: key.into(),
        field_type,
        options: vec![
            SelectOption {
                id: "o-s".into(),
                name: "S".into(),
                color: "#71717A".into(),
            },
            SelectOption {
                id: "o-m".into(),
                name: "M".into(),
                color: "#71717A".into(),
            },
        ],
        type_ids: Vec::new(),
        required_for_ready: required,
        show_on_card: false,
        position: "V".into(),
        archived_at: None,
    }
}

fn ready_input(values: &HashMap<String, Value>) -> DorInput<'_> {
    DorInput {
        has_project: true,
        description: "Context",
        template: "## Context\n",
        criteria: 1,
        project_has_repositories: true,
        has_repository: true,
        has_milestone: false,
        type_id: "t-feature",
        values,
    }
}

#[test]
fn validates_project_keys() {
    assert!(is_valid_project_key("SNOW"));
    assert!(is_valid_project_key("AB"));
    assert!(!is_valid_project_key("A"));
    assert!(!is_valid_project_key("ABCDEFG"));
    assert!(!is_valid_project_key("Ab"));
    assert!(!is_valid_project_key("A1"));
    assert!(!is_valid_project_key("INBOX"));
}

#[test]
fn parses_ticket_keys() {
    assert_eq!(parse_ticket_key("SNOW-12"), Some(("SNOW".into(), 12)));
    assert_eq!(parse_ticket_key("snow-3"), Some(("SNOW".into(), 3)));
    assert_eq!(parse_ticket_key("INBOX-4"), Some(("INBOX".into(), 4)));
    assert_eq!(parse_ticket_key("SNOW-0"), None);
    assert_eq!(parse_ticket_key("SNOW"), None);
    assert_eq!(parse_ticket_key("S-1"), None);
    assert_eq!(ticket_key(None, 4), "INBOX-4");
}

#[test]
fn validates_field_keys_colors_dates_and_urls() {
    assert!(is_valid_field_key("effort"));
    assert!(is_valid_field_key("story_size_2"));
    assert!(!is_valid_field_key("Effort"));
    assert!(!is_valid_field_key("2x"));
    assert!(!is_valid_field_key("a__b"));
    assert!(is_valid_color("#0EA5E9"));
    assert!(!is_valid_color("0EA5E9"));
    assert!(is_valid_date("2026-11-27"));
    assert!(!is_valid_date("2026-13-01"));
    for loose in ["2026-1-5", "+2026-01-05", " 2026-01-05", "2026-01-05 ", "02026-01-05"] {
        assert!(!is_valid_date(loose), "{loose}");
    }
    assert!(is_valid_url("https://example.com/merge_requests/4"));
    assert!(!is_valid_url("javascript:alert(1)"));
    assert!(!is_valid_url("file:///etc/passwd"));
    assert!(!is_valid_url("https://"));
}

#[test]
fn reads_a_project_tag_in_a_capture() {
    let is_demo = |key: &str| key == "DEMO";
    assert_eq!(
        split_capture_title("Night mode for the icon #demo", is_demo),
        ("Night mode for the icon".into(), Some("DEMO".into()))
    );
    assert_eq!(
        split_capture_title("Fix #1 issue", is_demo),
        ("Fix #1 issue".into(), None)
    );
    assert_eq!(
        split_capture_title("Look into #perf for #demo", is_demo),
        ("Look into #perf for".into(), Some("DEMO".into()))
    );
}

#[test]
fn a_complete_ticket_meets_the_default_dor() {
    let values = HashMap::new();
    let report = evaluate_dor(&ready_input(&values), &DorSettings::default(), &[]);
    assert!(report.is_met, "{report:?}");
    assert_eq!(report.checks.len(), 5, "milestone is off by default");
}

#[test]
fn each_missing_piece_fails_its_own_rule() {
    let values = HashMap::new();
    let mut input = ready_input(&values);
    input.description = "  ";
    input.criteria = 0;
    input.has_repository = false;
    input.has_project = false;
    let report = evaluate_dor(&input, &DorSettings::default(), &[]);
    assert_eq!(
        unmet_rules(&report),
        [
            DorRule::Project,
            DorRule::Description,
            DorRule::AcceptanceCriterion,
            DorRule::Repository
        ]
    );
}

#[test]
fn a_project_without_repository_does_not_ask_for_one() {
    let values = HashMap::new();
    let mut input = ready_input(&values);
    input.project_has_repositories = false;
    input.has_repository = false;
    assert!(evaluate_dor(&input, &DorSettings::default(), &[]).is_met);
}

#[test]
fn the_milestone_rule_is_optional() {
    let values = HashMap::new();
    let settings = DorSettings {
        milestone: true,
        ..DorSettings::default()
    };
    let report = evaluate_dor(&ready_input(&values), &settings, &[]);
    assert_eq!(unmet_rules(&report), [DorRule::Milestone]);
}

#[test]
fn a_required_field_blocks_the_dor_until_filled() {
    let effort = field("effort", FieldType::Select, true);
    let mut values = HashMap::new();
    let report = evaluate_dor(
        &ready_input(&values),
        &DorSettings::default(),
        std::slice::from_ref(&effort),
    );
    assert_eq!(unmet_rules(&report), [DorRule::RequiredFields]);
    assert_eq!(
        report.checks.last().map(|check| check.missing_fields.clone()),
        Some(vec!["effort".to_owned()])
    );
    values.insert(effort.id.clone(), json!("o-m"));
    assert!(evaluate_dor(&ready_input(&values), &DorSettings::default(), &[effort]).is_met);
}

#[test]
fn a_required_field_of_another_type_is_ignored() {
    let mut effort = field("effort", FieldType::Text, true);
    effort.type_ids = vec!["t-bug".into()];
    let values = HashMap::new();
    assert!(evaluate_dor(&ready_input(&values), &DorSettings::default(), &[effort]).is_met);
}

#[test]
fn detects_dependency_cycles() {
    let edges = vec![("a".to_owned(), "b".to_owned()), ("b".to_owned(), "c".to_owned())];
    assert!(creates_cycle(&edges, "c", "a"));
    assert!(creates_cycle(&edges, "a", "a"));
    assert!(!creates_cycle(&edges, "a", "c"));
    assert!(!creates_cycle(&edges, "d", "a"));
}

#[test]
fn lets_work_stack_on_a_dependency_in_progress_with_a_merge_request_only() {
    let link = |kind: LinkKind| Link {
        id: "l1".into(),
        kind,
        url: "https://git.example.com/demo/1".into(),
        title: String::new(),
    };
    let merge_request = [link(LinkKind::MergeRequest)];
    assert!(is_stacked_dependency(Category::InProgress, &merge_request));
    assert!(!is_stacked_dependency(
        Category::InProgress,
        &[link(LinkKind::Document)]
    ));
    assert!(!is_stacked_dependency(Category::InProgress, &[]));
    assert!(!is_stacked_dependency(Category::Ready, &merge_request));
}

#[test]
fn normalizes_field_values_by_type() {
    let select = field("effort", FieldType::Select, false);
    assert_eq!(normalize_field_value(&select, &json!("m")), Ok(json!("o-m")));
    assert!(normalize_field_value(&select, &json!("xl")).is_err());
    let multi = field("sizes", FieldType::MultiSelect, false);
    assert_eq!(
        normalize_field_value(&multi, &json!(["S", "o-s", "M"])),
        Ok(json!(["o-s", "o-m"]))
    );
    let number = field("points", FieldType::Number, false);
    assert!(normalize_field_value(&number, &json!("3")).is_err());
    let url = field("spec", FieldType::Url, false);
    assert!(normalize_field_value(&url, &json!("javascript:void(0)")).is_err());
    let date = field("due", FieldType::Date, false);
    assert_eq!(
        normalize_field_value(&date, &json!("2026-12-01")),
        Ok(json!("2026-12-01"))
    );
    assert_eq!(normalize_field_value(&date, &Value::Null), Ok(Value::Null));
    // A long text is counted in characters, as a description is.
    let notes = field("notes", FieldType::LongText, false);
    assert!(normalize_field_value(&notes, &json!("é".repeat(TEXT_MAX))).is_ok());
    assert!(normalize_field_value(&notes, &json!("e".repeat(TEXT_MAX + 1))).is_err());
}

#[test]
fn a_ticket_stagnates_only_in_progress() {
    let now = parse_time("2026-11-27T10:00:00Z").expect("time");
    assert!(is_ticket_stale(Category::InProgress, "2026-11-20T10:00:00Z", now, 7));
    assert!(!is_ticket_stale(Category::InProgress, "2026-11-21T10:00:00Z", now, 7));
    assert!(!is_ticket_stale(Category::Ready, "2026-10-01T10:00:00Z", now, 7));
}

#[test]
fn a_description_left_as_the_template_is_not_filled() {
    let values = HashMap::new();
    let mut input = ready_input(&values);
    input.description = "## Context\n";
    let report = evaluate_dor(&input, &DorSettings::default(), &[]);
    assert_eq!(unmet_rules(&report), [DorRule::Description]);
}
