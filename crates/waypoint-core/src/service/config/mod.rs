// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The global configuration: statuses in fixed categories, ticket types, custom fields, labels, settings.

use waypoint_api::{
    Actor, ActorKind, Category, Configuration, CustomField, Label, Limits, Preferences, Settings, Status, TicketType,
};

use crate::rules::{NAME_MAX, active_dor_rules, is_valid_color};
use crate::store::Tx;
use crate::{Error, Result, Workspace, new_id, seed};

mod fields;
mod labels;
mod portable;
mod settings;
mod statuses;
mod types;

pub const LIMITS: Limits = Limits {
    statuses_per_category: 6,
    ticket_types: 10,
    active_custom_fields: 20,
    fields_on_card: 4,
};

const SETTINGS_KEY: &str = "settings";
pub(crate) const INBOX_SEQ_KEY: &str = "inbox_seq";
pub const CONFIG_SCHEMA_VERSION: u32 = 1;
const DEFAULT_COLOR: &str = "#71717A";

/// The configuration read once per transaction, with the lookups the services need.
pub struct Loaded {
    pub statuses: Vec<Status>,
    pub types: Vec<TicketType>,
    pub fields: Vec<CustomField>,
    pub labels: Vec<Label>,
    pub settings: Settings,
    pub actors: Vec<Actor>,
}

impl Loaded {
    pub fn load(tx: &dyn Tx) -> Result<Self> {
        Ok(Loaded {
            statuses: tx.statuses()?,
            types: tx.ticket_types()?,
            fields: tx.custom_fields()?,
            labels: tx.labels()?,
            settings: read_settings(tx)?,
            actors: tx.actors()?,
        })
    }

    pub fn status(&self, id: &str) -> Result<&Status> {
        self.statuses
            .iter()
            .find(|status| status.id == id)
            .ok_or_else(|| Error::not_found(format!("status `{id}`")))
    }

    pub fn category_of(&self, status_id: &str) -> Category {
        self.status(status_id).map_or(Category::Draft, |status| status.category)
    }

    pub fn default_status(&self, category: Category) -> Result<&Status> {
        let active = || {
            self.statuses
                .iter()
                .filter(|s| s.category == category && s.archived_at.is_none())
        };
        active()
            .find(|status| status.is_default)
            .or_else(|| active().next())
            .ok_or_else(|| Error::Conflict(format!("no status in the category {}", category.as_str())))
    }

    /// A status by id, by name (any case) or by category name, which stands for its default status.
    /// A category name never lands in another category: a status named `Draft` in done leaves `draft`
    /// to the draft category, while a status `Done` of the done category still answers to `done`.
    pub fn resolve_status(&self, wanted: &str) -> Result<&Status> {
        let wanted = wanted.trim();
        let active = self.statuses.iter().filter(|status| status.archived_at.is_none());
        let named = |s: &&Status| s.name.to_lowercase() == wanted.to_lowercase();
        if let Some(status) = active.clone().find(|s| s.id == wanted) {
            return Ok(status);
        }
        if let Some(category) = Category::parse(wanted) {
            return match active.clone().filter(|s| s.category == category).find(named) {
                Some(status) => Ok(status),
                None => self.default_status(category),
            };
        }
        if let Some(status) = active.clone().find(named) {
            return Ok(status);
        }
        Err(Error::invalid(
            "status",
            format!(
                "unknown status `{wanted}`; known: {}",
                active.map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")
            ),
        ))
    }

    pub fn resolve_type(&self, wanted: &str) -> Result<&TicketType> {
        let wanted = wanted.trim();
        let active = self.types.iter().filter(|kind| kind.archived_at.is_none());
        active
            .clone()
            .find(|t| t.id == wanted || t.name.to_lowercase() == wanted.to_lowercase())
            .ok_or_else(|| {
                Error::invalid(
                    "type",
                    format!(
                        "unknown ticket type `{wanted}`; known: {}",
                        active.map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ")
                    ),
                )
            })
    }

    pub fn first_type(&self) -> Result<&TicketType> {
        self.types
            .iter()
            .find(|kind| kind.archived_at.is_none())
            .ok_or_else(|| Error::Conflict("no ticket type is configured".into()))
    }

    pub fn field_by_key(&self, key: &str) -> Option<&CustomField> {
        self.fields.iter().find(|field| field.key == key)
    }

    pub fn actor(&self, wanted: &str) -> Option<&Actor> {
        let wanted = wanted.trim().trim_start_matches('@');
        self.actors
            .iter()
            .find(|actor| actor.id == wanted || actor.handle.eq_ignore_ascii_case(wanted))
    }
}

pub(crate) fn read_settings(tx: &dyn Tx) -> Result<Settings> {
    Ok(tx
        .setting(SETTINGS_KEY)?
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default())
}

fn write_settings(tx: &mut dyn Tx, settings: &Settings) -> Result<()> {
    tx.set_setting(
        SETTINGS_KEY,
        &serde_json::to_value(settings).map_err(|e| Error::Storage(e.to_string()))?,
    )
}

fn check_color(color: Option<&str>) -> Result<String> {
    match color {
        None => Ok(DEFAULT_COLOR.into()),
        Some(color) if is_valid_color(color) => Ok(color.to_uppercase()),
        Some(_) => Err(Error::invalid("color", "expected a color #RRGGBB")),
    }
}

fn last_position<'a>(positions: impl Iterator<Item = &'a str>) -> Option<String> {
    positions.max().map(str::to_owned)
}

impl Workspace {
    /// Seeds the configuration of a new workspace (statuses, types, settings) and leaves an existing one
    /// alone. A server seeds the configuration without any local human: its members come later.
    pub fn seed(&self, language: &str) -> Result<()> {
        self.write(|tx| seed_configuration(tx, language))
    }

    /// Seeds a new workspace (statuses, types, settings, the local human) and leaves an existing one alone.
    /// Returns the human actor.
    pub fn initialize(&self, language: &str, human_name: &str) -> Result<Actor> {
        self.write(|tx| {
            seed_configuration(tx, language)?;
            if let Some(human) = tx.actors()?.into_iter().find(|actor| actor.kind == ActorKind::Human) {
                return Ok(human);
            }
            let name = human_name.trim();
            let display_name = if name.is_empty() {
                "Me".to_owned()
            } else {
                name.chars().take(NAME_MAX).collect()
            };
            let handle = handle_from(&display_name);
            let human = Actor {
                id: new_id(),
                kind: ActorKind::Human,
                handle,
                display_name,
                created_at: self.now(),
            };
            self.insert_new_actor(tx, &human)?;
            // The first person reads the application in the language its statuses were seeded in.
            let preferences = Preferences {
                language: seed_language(language).into(),
                ..Preferences::default()
            };
            tx.set_preferences(&human.id, &preferences)?;
            Ok(human)
        })
    }

    pub fn configuration(&self) -> Result<Configuration> {
        self.read(|tx| {
            let loaded = Loaded::load(tx)?;
            Ok(Configuration {
                active_dor_rules: active_dor_rules(&loaded.settings.dor),
                statuses: loaded.statuses,
                types: loaded.types,
                custom_fields: loaded.fields,
                labels: loaded.labels,
                settings: loaded.settings,
                limits: LIMITS,
            })
        })
    }
}

fn seed_configuration(tx: &mut dyn Tx, language: &str) -> Result<()> {
    if tx.statuses()?.is_empty() {
        let (statuses, types) = seed::defaults(language);
        for status in &statuses {
            tx.upsert_status(status)?;
        }
        for kind in &types {
            tx.upsert_ticket_type(kind)?;
        }
        write_settings(tx, &Settings::default())?;
    }
    Ok(())
}

fn seed_language(language: &str) -> &'static str {
    if language.starts_with("fr") { "fr" } else { "en" }
}

/// The handle every name without a latin letter or digit took before such names got one of their own.
pub(crate) const FALLBACK_HANDLE: &str = "me";

/// A handle from a display name: lower case, letters, digits and dashes. A name with none of them (all
/// Cyrillic, say) gets `actor-` and a hash of the name, so two such names never share an actor.
pub(crate) fn handle_from(name: &str) -> String {
    if is_hashed_handle(name) {
        let name = name.trim();
        // FNV-1a: stable across builds and platforms, unlike the hasher of the standard library.
        let hash = name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
        return format!("actor-{hash:08x}");
    }
    let base = ascii_handle(name);
    if base.is_empty() { FALLBACK_HANDLE.into() } else { base }
}

/// Whether a name holds no latin letter or digit, and so takes a hashed handle.
pub(crate) fn is_hashed_handle(name: &str) -> bool {
    ascii_handle(name).is_empty() && !name.trim().is_empty()
}

fn ascii_handle(name: &str) -> String {
    let mut handle = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            handle.push(c);
        } else if !handle.ends_with('-') && !handle.is_empty() {
            handle.push('-');
        }
    }
    handle.trim_matches('-').chars().take(40).collect()
}
