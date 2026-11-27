// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The configuration a new workspace starts with, in the language of the person who opens it.

use waypoint_api::{Category, Status, TicketType};

use crate::new_id;
use crate::rules::position;

struct Words {
    statuses: [(Category, &'static str, &'static str); 7],
    types: [(&'static str, &'static str, &'static str, &'static str); 3],
}

const FRENCH: Words = Words {
    statuses: [
        (Category::Triage, "Inbox", "#71717A"),
        (Category::Draft, "À cadrer", "#F59E0B"),
        (Category::Ready, "Prêt", "#2563EB"),
        (Category::InProgress, "En cours", "#7C3AED"),
        (Category::InProgress, "En revue", "#7C3AED"),
        (Category::Done, "Terminé", "#16A34A"),
        (Category::Cancelled, "Abandonné", "#A1A1AA"),
    ],
    types: [
        (
            "Feature",
            "star",
            "#0D9488",
            "## Contexte\n\n\n## Comportement attendu\n\n\n## Notes techniques\n",
        ),
        (
            "Bug",
            "bug",
            "#DC2626",
            "## Contexte\n\n\n## Comportement attendu\n\n\n## Comportement observé\n\n\n## Notes techniques\n",
        ),
        ("Tâche", "check", "#71717A", "## Contexte\n\n\n## Notes techniques\n"),
    ],
};

const ENGLISH: Words = Words {
    statuses: [
        (Category::Triage, "Inbox", "#71717A"),
        (Category::Draft, "To refine", "#F59E0B"),
        (Category::Ready, "Ready", "#2563EB"),
        (Category::InProgress, "In progress", "#7C3AED"),
        (Category::InProgress, "In review", "#7C3AED"),
        (Category::Done, "Done", "#16A34A"),
        (Category::Cancelled, "Cancelled", "#A1A1AA"),
    ],
    types: [
        (
            "Feature",
            "star",
            "#0D9488",
            "## Context\n\n\n## Expected behavior\n\n\n## Technical notes\n",
        ),
        (
            "Bug",
            "bug",
            "#DC2626",
            "## Context\n\n\n## Expected behavior\n\n\n## Observed behavior\n\n\n## Technical notes\n",
        ),
        ("Task", "check", "#71717A", "## Context\n\n\n## Technical notes\n"),
    ],
};

pub fn defaults(language: &str) -> (Vec<Status>, Vec<TicketType>) {
    let words = if language.starts_with("fr") { &FRENCH } else { &ENGLISH };
    let mut last: Option<String> = None;
    let mut seen = Vec::new();
    let statuses = words
        .statuses
        .iter()
        .map(|(category, name, color)| {
            let place = position::after(last.as_deref());
            last = Some(place.clone());
            let is_default = !seen.contains(category);
            seen.push(*category);
            Status {
                id: new_id(),
                category: *category,
                name: (*name).into(),
                color: (*color).into(),
                position: place,
                is_default,
                archived_at: None,
            }
        })
        .collect();
    let mut last: Option<String> = None;
    let types = words
        .types
        .iter()
        .map(|(name, icon, color, template)| {
            let place = position::after(last.as_deref());
            last = Some(place.clone());
            TicketType {
                id: new_id(),
                name: (*name).into(),
                icon: (*icon).into(),
                color: (*color).into(),
                template: (*template).into(),
                position: place,
                archived_at: None,
            }
        })
        .collect();
    (statuses, types)
}
