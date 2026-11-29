// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Invented data at scale: neutral project names, lorem-free titles built from a small vocabulary.

use waypoint_api::{NewLabel, NewMilestone, NewProject, NewRepository, NewTicket, Priority};
use waypoint_core::Workspace;

const NOUNS: [&str; 12] = [
    "parser",
    "settings page",
    "export",
    "search",
    "sync",
    "onboarding",
    "report",
    "cache",
    "login form",
    "theme",
    "import",
    "dashboard",
];
const VERBS: [&str; 8] = [
    "Build", "Fix", "Refine", "Document", "Speed up", "Test", "Split", "Review",
];
const LABELS: [&str; 3] = ["backend", "frontend", "docs"];
const PRIORITIES: [Priority; 5] = [
    Priority::None,
    Priority::Low,
    Priority::Medium,
    Priority::High,
    Priority::Urgent,
];

fn project_key(index: usize) -> String {
    let a = (b'A' + (index / 26 % 26) as u8) as char;
    let b = (b'A' + (index % 26) as u8) as char;
    format!("P{a}{b}")
}

pub fn seed(ws: &Workspace, projects: usize, tickets_per_project: usize) {
    ws.initialize("en", "Sam Example").expect("initialize");
    let me = ws.human_ctx().expect("human");
    let agent = ws.ensure_agent("demo-agent").expect("agent");
    for p in 0..projects {
        let key = project_key(p);
        ws.create_project(
            &me,
            NewProject {
                key: key.clone(),
                name: format!("Sample project {}", p + 1),
                description: Some("An invented project to try Waypoint at scale.".into()),
                color: None,
                icon: None,
                repositories: Some(vec![NewRepository {
                    name: format!("sample-{}", p + 1),
                    remote_url: format!("https://git.example.com/sample/{}.git", p + 1),
                    local_path: None,
                    default_branch: None,
                }]),
            },
        )
        .expect("project");
        for (m, name) in ["Foundation", "First release"].iter().enumerate() {
            ws.create_milestone(
                &me,
                NewMilestone {
                    project: key.clone(),
                    name: (*name).into(),
                    goal: Some("A usable increment.".into()),
                    start_date: Some(format!("2026-{:02}-01", 10 + m)),
                    target_date: Some(format!("2026-{:02}-28", 11 + m)),
                },
            )
            .expect("milestone");
        }
        // Only an administrator creates a label: the agent's batches name the ones made here.
        for name in LABELS {
            ws.create_label(
                &me,
                NewLabel {
                    project: Some(key.clone()),
                    name: name.into(),
                    color: None,
                },
            )
            .expect("label");
        }
        let batch: Vec<NewTicket> = (0..tickets_per_project)
            .map(|t| NewTicket {
                title: format!(
                    "{} the {} ({})",
                    VERBS[t % VERBS.len()],
                    NOUNS[(t / 3) % NOUNS.len()],
                    t + 1
                ),
                description: Some("Context of the work, invented for the sample.".into()),
                r#type: None,
                status: Some(["To refine", "Ready", "Ready", "Done", "To refine"][t % 5].into()),
                priority: Some(PRIORITIES[t % PRIORITIES.len()]),
                milestone: Some(if t % 2 == 0 { "Foundation" } else { "First release" }.into()),
                repository: None,
                acceptance_criteria: Some(vec!["It behaves as described".into(), "It is tested".into()]),
                subtasks: Some(vec!["Write it".into()]),
                labels: Some(vec![LABELS[t % LABELS.len()].into()]),
                custom_fields: None,
                depends_on: (t % 7 == 6).then(|| vec![format!("#{}", t)]),
                assignees: None,
            })
            .collect();
        // Batches of 100 keep each transaction short, as an agent would send them.
        for chunk in batch.chunks(100) {
            ws.create_tickets(if p % 2 == 0 { &me } else { &agent }, &key, chunk.to_vec())
                .expect("tickets");
        }
    }
}
