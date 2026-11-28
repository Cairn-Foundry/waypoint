// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The global configuration: statuses in fixed categories, ticket types, custom fields, labels, settings.

use serde_json::{Value, json};
use waypoint_api::{
    Actor, ActorKind, Category, ConfigFile, Configuration, CustomField, CustomFieldPatch, FieldType, Label, LabelPatch,
    Limits, NewCustomField, NewLabel, NewStatus, NewTicketType, SelectOption, Settings, SettingsPatch, Status,
    StatusPatch, TicketType, TicketTypePatch,
};

use super::{Entity, clean_text, find_project, require_human};
use crate::rules::{NAME_MAX, active_dor_rules, is_valid_color, is_valid_field_key, position};
use crate::store::Tx;
use crate::{ActorCtx, Error, Result, Workspace, new_id, seed};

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
    pub fn resolve_status(&self, wanted: &str) -> Result<&Status> {
        let wanted = wanted.trim();
        let active = self.statuses.iter().filter(|status| status.archived_at.is_none());
        if let Some(status) = active
            .clone()
            .find(|s| s.id == wanted || s.name.to_lowercase() == wanted.to_lowercase())
        {
            return Ok(status);
        }
        if let Some(category) = Category::parse(wanted) {
            return self.default_status(category);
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
    /// Seeds a new workspace (statuses, types, settings, the local human) and leaves an existing one alone.
    /// Returns the human actor.
    /// Seeds the configuration of a new workspace (statuses, types, settings) and leaves an existing one
    /// alone. A server seeds the configuration without any local human: its members come later.
    pub fn seed(&self, language: &str) -> Result<()> {
        self.write(|tx| seed_configuration(tx, language))
    }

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
            tx.insert_actor(&human)?;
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

    pub fn create_status(&self, ctx: &ActorCtx, input: NewStatus) -> Result<Status> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let statuses = tx.statuses()?;
            let name = clean_text("name", &input.name, 40, true)?;
            let in_category: Vec<&Status> = statuses
                .iter()
                .filter(|s| s.category == input.category && s.archived_at.is_none())
                .collect();
            if in_category.len() as u32 >= LIMITS.statuses_per_category {
                return Err(Error::invalid(
                    "category",
                    format!("{} statuses per category at most", LIMITS.statuses_per_category),
                ));
            }
            if statuses
                .iter()
                .any(|s| s.archived_at.is_none() && s.name.to_lowercase() == name.to_lowercase())
            {
                return Err(Error::invalid("name", "a status already has this name"));
            }
            // A new status lands at the end of its category, before the first status of the next one.
            let after = in_category
                .iter()
                .map(|s| s.position.as_str())
                .max()
                .map(str::to_owned)
                .or_else(|| {
                    statuses
                        .iter()
                        .filter(|s| s.category < input.category)
                        .map(|s| s.position.as_str())
                        .max()
                        .map(str::to_owned)
                });
            let before = statuses
                .iter()
                .filter(|s| s.category > input.category && after.as_deref().is_none_or(|a| s.position.as_str() > a))
                .map(|s| s.position.as_str())
                .min();
            let status = Status {
                id: new_id(),
                category: input.category,
                name,
                color: check_color(input.color.as_deref())?,
                position: position::between(after.as_deref(), before),
                is_default: in_category.is_empty(),
                archived_at: None,
            };
            tx.upsert_status(&status)?;
            self.log(
                tx,
                ctx,
                Entity::config("status", &status.id),
                "status.created",
                json!({ "name": status.name, "category": status.category }),
            )?;
            Ok(status)
        })
    }

    pub fn update_status(&self, ctx: &ActorCtx, id: &str, patch: StatusPatch) -> Result<Status> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let statuses = tx.statuses()?;
            let mut status = statuses
                .iter()
                .find(|s| s.id == id)
                .cloned()
                .ok_or_else(|| Error::not_found(format!("status `{id}`")))?;
            if let Some(name) = patch.name {
                let name = clean_text("name", &name, 40, true)?;
                if statuses.iter().any(|s| {
                    s.id != status.id && s.archived_at.is_none() && s.name.to_lowercase() == name.to_lowercase()
                }) {
                    return Err(Error::invalid("name", "a status already has this name"));
                }
                status.name = name;
            }
            if let Some(color) = patch.color {
                status.color = check_color(Some(&color))?;
            }
            if let Some(archived) = patch.archived {
                if archived && status.archived_at.is_none() {
                    let others = statuses
                        .iter()
                        .filter(|s| s.id != status.id && s.category == status.category && s.archived_at.is_none())
                        .count();
                    if others == 0 {
                        return Err(Error::Conflict("a category always keeps at least one status".into()));
                    }
                    let used = tx.list_tickets(&crate::store::TicketQuery {
                        status_id: Some(status.id.clone()),
                        ..Default::default()
                    })?;
                    if !used.is_empty() {
                        return Err(Error::Conflict(format!(
                            "{} tickets are in this status: move them first",
                            used.len()
                        )));
                    }
                    status.archived_at = Some(self.now());
                    if status.is_default {
                        status.is_default = false;
                        if let Some(next) = statuses
                            .iter()
                            .find(|s| s.id != status.id && s.category == status.category && s.archived_at.is_none())
                        {
                            let mut next = next.clone();
                            next.is_default = true;
                            tx.upsert_status(&next)?;
                        }
                    }
                } else if !archived {
                    let active = statuses
                        .iter()
                        .filter(|s| s.category == status.category && s.archived_at.is_none() && s.id != status.id)
                        .count();
                    if active as u32 >= LIMITS.statuses_per_category {
                        return Err(Error::invalid(
                            "archived",
                            format!("{} statuses per category at most", LIMITS.statuses_per_category),
                        ));
                    }
                    status.archived_at = None;
                }
            }
            if patch.is_default == Some(true) && status.archived_at.is_none() && !status.is_default {
                for other in statuses
                    .iter()
                    .filter(|s| s.category == status.category && s.is_default && s.id != status.id)
                {
                    let mut other = other.clone();
                    other.is_default = false;
                    tx.upsert_status(&other)?;
                }
                status.is_default = true;
            }
            tx.upsert_status(&status)?;
            self.log(
                tx,
                ctx,
                Entity::config("status", &status.id),
                "status.updated",
                json!({ "name": status.name }),
            )?;
            Ok(status)
        })
    }

    /// Moves a status inside its category: the categories themselves never reorder.
    pub fn move_status(&self, ctx: &ActorCtx, id: &str, after: Option<&str>) -> Result<Status> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let mut statuses = tx.statuses()?;
            statuses.sort_by(|a, b| a.position.cmp(&b.position));
            let mut status = statuses
                .iter()
                .find(|s| s.id == id)
                .cloned()
                .ok_or_else(|| Error::not_found(format!("status `{id}`")))?;
            let siblings: Vec<&Status> = statuses
                .iter()
                .filter(|s| s.category == status.category && s.id != status.id)
                .collect();
            let index = match after {
                None => 0,
                Some(after) => siblings
                    .iter()
                    .position(|s| s.id == after)
                    .map(|i| i + 1)
                    .ok_or_else(|| Error::invalid("after", "not a status of the same category"))?,
            };
            let lower = if index == 0 {
                statuses
                    .iter()
                    .filter(|s| s.category < status.category)
                    .map(|s| s.position.clone())
                    .max()
            } else {
                Some(siblings[index - 1].position.clone())
            };
            let upper = siblings.get(index).map(|s| s.position.clone()).or_else(|| {
                statuses
                    .iter()
                    .filter(|s| s.category > status.category)
                    .map(|s| s.position.clone())
                    .min()
            });
            status.position = position::between(lower.as_deref(), upper.as_deref());
            tx.upsert_status(&status)?;
            self.log(tx, ctx, Entity::config("status", &status.id), "status.moved", json!({}))?;
            Ok(status)
        })
    }

    pub fn create_ticket_type(&self, ctx: &ActorCtx, input: NewTicketType) -> Result<TicketType> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let types = tx.ticket_types()?;
            if types.iter().filter(|t| t.archived_at.is_none()).count() as u32 >= LIMITS.ticket_types {
                return Err(Error::invalid(
                    "name",
                    format!("{} ticket types at most", LIMITS.ticket_types),
                ));
            }
            let name = clean_text("name", &input.name, 40, true)?;
            if types
                .iter()
                .any(|t| t.archived_at.is_none() && t.name.to_lowercase() == name.to_lowercase())
            {
                return Err(Error::invalid("name", "a type already has this name"));
            }
            let kind = TicketType {
                id: new_id(),
                name,
                icon: clean_text("icon", input.icon.as_deref().unwrap_or("circle"), 40, true)?,
                color: check_color(input.color.as_deref())?,
                template: clean_text("template", input.template.as_deref().unwrap_or(""), 20_000, false)?,
                position: position::after(last_position(types.iter().map(|t| t.position.as_str())).as_deref()),
                archived_at: None,
            };
            tx.upsert_ticket_type(&kind)?;
            self.log(
                tx,
                ctx,
                Entity::config("ticket_type", &kind.id),
                "ticket_type.created",
                json!({ "name": kind.name }),
            )?;
            Ok(kind)
        })
    }

    pub fn update_ticket_type(&self, ctx: &ActorCtx, id: &str, patch: TicketTypePatch) -> Result<TicketType> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let types = tx.ticket_types()?;
            let mut kind = types
                .iter()
                .find(|t| t.id == id)
                .cloned()
                .ok_or_else(|| Error::not_found(format!("ticket type `{id}`")))?;
            if let Some(name) = patch.name {
                let name = clean_text("name", &name, 40, true)?;
                if types
                    .iter()
                    .any(|t| t.id != kind.id && t.archived_at.is_none() && t.name.to_lowercase() == name.to_lowercase())
                {
                    return Err(Error::invalid("name", "a type already has this name"));
                }
                kind.name = name;
            }
            if let Some(icon) = patch.icon {
                kind.icon = clean_text("icon", &icon, 40, true)?;
            }
            if let Some(color) = patch.color {
                kind.color = check_color(Some(&color))?;
            }
            if let Some(template) = patch.template {
                kind.template = clean_text("template", &template, 20_000, false)?;
            }
            match patch.archived {
                Some(true) if kind.archived_at.is_none() => {
                    if types.iter().filter(|t| t.archived_at.is_none()).count() <= 1 {
                        return Err(Error::Conflict("at least one ticket type stays active".into()));
                    }
                    kind.archived_at = Some(self.now());
                }
                Some(false) => kind.archived_at = None,
                _ => {}
            }
            tx.upsert_ticket_type(&kind)?;
            self.log(
                tx,
                ctx,
                Entity::config("ticket_type", &kind.id),
                "ticket_type.updated",
                json!({ "name": kind.name }),
            )?;
            Ok(kind)
        })
    }

    pub fn create_custom_field(&self, ctx: &ActorCtx, input: NewCustomField) -> Result<CustomField> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let fields = tx.custom_fields()?;
            let types = tx.ticket_types()?;
            if fields.iter().filter(|f| f.archived_at.is_none()).count() as u32 >= LIMITS.active_custom_fields {
                return Err(Error::invalid(
                    "key",
                    format!("{} active custom fields at most", LIMITS.active_custom_fields),
                ));
            }
            if !is_valid_field_key(&input.key) {
                return Err(Error::invalid("key", "snake_case, starting with a letter"));
            }
            if fields.iter().any(|f| f.key == input.key) {
                return Err(Error::invalid("key", "a field already has this key"));
            }
            let options = new_options(input.options.unwrap_or_default())?;
            if matches!(input.field_type, FieldType::Select | FieldType::MultiSelect) && options.is_empty() {
                return Err(Error::invalid("options", "a select field needs at least one option"));
            }
            let type_ids = check_type_ids(&types, input.type_ids.unwrap_or_default())?;
            let show_on_card = input.show_on_card.unwrap_or(false);
            if show_on_card
                && fields
                    .iter()
                    .filter(|f| f.show_on_card && f.archived_at.is_none())
                    .count() as u32
                    >= LIMITS.fields_on_card
            {
                return Err(Error::invalid(
                    "show_on_card",
                    format!("{} fields on a card at most", LIMITS.fields_on_card),
                ));
            }
            let field = CustomField {
                id: new_id(),
                key: input.key,
                name: clean_text("name", &input.name, 40, true)?,
                field_type: input.field_type,
                options,
                type_ids,
                required_for_ready: input.required_for_ready.unwrap_or(false),
                show_on_card,
                position: position::after(last_position(fields.iter().map(|f| f.position.as_str())).as_deref()),
                archived_at: None,
            };
            tx.upsert_custom_field(&field)?;
            self.log(
                tx,
                ctx,
                Entity::config("custom_field", &field.id),
                "custom_field.created",
                json!({ "key": field.key }),
            )?;
            Ok(field)
        })
    }

    pub fn update_custom_field(&self, ctx: &ActorCtx, id: &str, patch: CustomFieldPatch) -> Result<CustomField> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let fields = tx.custom_fields()?;
            let types = tx.ticket_types()?;
            let mut field = fields
                .iter()
                .find(|f| f.id == id)
                .cloned()
                .ok_or_else(|| Error::not_found(format!("custom field `{id}`")))?;
            if let Some(name) = patch.name {
                field.name = clean_text("name", &name, 40, true)?;
            }
            if let Some(field_type) = patch.field_type.filter(|t| *t != field.field_type) {
                if !tx.values_of_field(&field.id)?.is_empty() {
                    return Err(Error::Conflict(
                        "the type of a field that holds values cannot change".into(),
                    ));
                }
                field.field_type = field_type;
            }
            if let Some(options) = patch.add_options {
                let added = new_options(options)?;
                for option in &added {
                    if field
                        .options
                        .iter()
                        .any(|o| o.name.to_lowercase() == option.name.to_lowercase())
                    {
                        return Err(Error::invalid(
                            "add_options",
                            format!("the option `{}` exists", option.name),
                        ));
                    }
                }
                field.options.extend(added);
            }
            if let Some(renamed) = patch.rename_options {
                for option in renamed {
                    let slot =
                        field.options.iter_mut().find(|o| o.id == option.id).ok_or_else(|| {
                            Error::invalid("rename_options", format!("unknown option `{}`", option.id))
                        })?;
                    slot.name = clean_text("rename_options", &option.name, 40, true)?;
                    slot.color = check_color(Some(&option.color))?;
                }
            }
            if let Some(type_ids) = patch.type_ids {
                field.type_ids = check_type_ids(&types, type_ids)?;
            }
            if let Some(required) = patch.required_for_ready {
                field.required_for_ready = required;
            }
            if let Some(show) = patch.show_on_card {
                if show
                    && !field.show_on_card
                    && fields
                        .iter()
                        .filter(|f| f.show_on_card && f.archived_at.is_none())
                        .count() as u32
                        >= LIMITS.fields_on_card
                {
                    return Err(Error::invalid(
                        "show_on_card",
                        format!("{} fields on a card at most", LIMITS.fields_on_card),
                    ));
                }
                field.show_on_card = show;
            }
            match patch.archived {
                Some(true) => field.archived_at = field.archived_at.take().or_else(|| Some(self.now())),
                Some(false) if field.archived_at.is_some() => {
                    if fields.iter().filter(|f| f.archived_at.is_none()).count() as u32 >= LIMITS.active_custom_fields {
                        return Err(Error::invalid(
                            "archived",
                            format!("{} active custom fields at most", LIMITS.active_custom_fields),
                        ));
                    }
                    field.archived_at = None;
                }
                _ => {}
            }
            if matches!(field.field_type, FieldType::Select | FieldType::MultiSelect) && field.options.is_empty() {
                return Err(Error::invalid("options", "a select field needs at least one option"));
            }
            tx.upsert_custom_field(&field)?;
            self.log(
                tx,
                ctx,
                Entity::config("custom_field", &field.id),
                "custom_field.updated",
                json!({ "key": field.key }),
            )?;
            Ok(field)
        })
    }

    /// Deletes a field that never held a value; one with values is archived instead, keeping them.
    pub fn delete_custom_field(&self, ctx: &ActorCtx, id: &str) -> Result<()> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let mut field = tx
                .custom_fields()?
                .into_iter()
                .find(|f| f.id == id)
                .ok_or_else(|| Error::not_found(format!("custom field `{id}`")))?;
            if !tx.values_of_field(id)?.is_empty() {
                return Err(Error::Conflict("this field holds values: archive it instead".into()));
            }
            field.archived_at = Some(self.now());
            field.key = format!("deleted_{}", field.id.replace('-', "_"));
            tx.upsert_custom_field(&field)?;
            self.log(
                tx,
                ctx,
                Entity::config("custom_field", id),
                "custom_field.deleted",
                json!({}),
            )?;
            Ok(())
        })
    }

    /// Removes a select option; the tickets holding it get `replacement` (or nothing).
    pub fn remove_field_option(
        &self,
        ctx: &ActorCtx,
        field_id: &str,
        option_id: &str,
        replacement: Option<&str>,
    ) -> Result<CustomField> {
        require_human(ctx, "change the configuration")?;
        self.write(|tx| {
            let mut field = tx
                .custom_fields()?
                .into_iter()
                .find(|f| f.id == field_id)
                .ok_or_else(|| Error::not_found(format!("custom field `{field_id}`")))?;
            if !field.options.iter().any(|o| o.id == option_id) {
                return Err(Error::not_found(format!("option `{option_id}`")));
            }
            if let Some(replacement) = replacement
                && (replacement == option_id || !field.options.iter().any(|o| o.id == replacement))
            {
                return Err(Error::invalid("replacement", "pick another option of the same field"));
            }
            let used: Vec<(String, Value)> = tx
                .values_of_field(field_id)?
                .into_iter()
                .filter(|(_, value)| match value {
                    Value::String(id) => id == option_id,
                    Value::Array(ids) => ids.iter().any(|id| id == option_id),
                    _ => false,
                })
                .collect();
            if !used.is_empty()
                && replacement.is_none()
                && field.field_type == FieldType::Select
                && field.required_for_ready
            {
                return Err(Error::invalid(
                    "replacement",
                    "tickets hold this option: choose a replacement",
                ));
            }
            for (ticket_id, value) in used {
                let next = match value {
                    Value::Array(ids) => {
                        let mut out: Vec<Value> = Vec::new();
                        for id in ids {
                            let id = if id == option_id {
                                match replacement {
                                    Some(r) => Value::String(r.to_owned()),
                                    None => continue,
                                }
                            } else {
                                id
                            };
                            if !out.contains(&id) {
                                out.push(id);
                            }
                        }
                        Value::Array(out)
                    }
                    _ => replacement.map_or(Value::Null, |r| Value::String(r.to_owned())),
                };
                tx.set_field_value(&ticket_id, field_id, (!next.is_null()).then_some(&next))?;
            }
            field.options.retain(|o| o.id != option_id);
            if field.options.is_empty() {
                return Err(Error::invalid("options", "a select field needs at least one option"));
            }
            tx.upsert_custom_field(&field)?;
            self.log(
                tx,
                ctx,
                Entity::config("custom_field", field_id),
                "custom_field.option_removed",
                json!({ "option": option_id, "replacement": replacement }),
            )?;
            Ok(field)
        })
    }

    pub fn create_label(&self, ctx: &ActorCtx, input: NewLabel) -> Result<Label> {
        self.write(|tx| {
            let project_id = match input.project.as_deref() {
                Some(project) => Some(find_project(tx, project)?.id),
                None => {
                    require_human(ctx, "create a global label")?;
                    None
                }
            };
            let label = self.insert_label(tx, ctx, project_id, &input.name, input.color.as_deref())?;
            Ok(label)
        })
    }

    pub(crate) fn insert_label(
        &self,
        tx: &mut dyn Tx,
        ctx: &ActorCtx,
        project_id: Option<String>,
        name: &str,
        color: Option<&str>,
    ) -> Result<Label> {
        let name = clean_text("name", name, 40, true)?;
        let labels = tx.labels()?;
        if labels
            .iter()
            .any(|l| l.project_id == project_id && l.name.to_lowercase() == name.to_lowercase())
        {
            return Err(Error::invalid("name", "a label already has this name"));
        }
        let label = Label {
            id: new_id(),
            project_id,
            name,
            color: check_color(color)?,
        };
        tx.upsert_label(&label)?;
        self.log(
            tx,
            ctx,
            Entity {
                kind: "label",
                id: &label.id,
                ticket_id: None,
                project_id: label.project_id.as_deref(),
            },
            "label.created",
            json!({ "name": label.name }),
        )?;
        Ok(label)
    }

    pub fn update_label(&self, ctx: &ActorCtx, id: &str, patch: LabelPatch) -> Result<Label> {
        self.write(|tx| {
            let labels = tx.labels()?;
            let mut label = labels
                .iter()
                .find(|l| l.id == id)
                .cloned()
                .ok_or_else(|| Error::not_found(format!("label `{id}`")))?;
            if label.project_id.is_none() {
                require_human(ctx, "change a global label")?;
            }
            if let Some(name) = patch.name {
                let name = clean_text("name", &name, 40, true)?;
                if labels.iter().any(|l| {
                    l.id != label.id && l.project_id == label.project_id && l.name.to_lowercase() == name.to_lowercase()
                }) {
                    return Err(Error::invalid("name", "a label already has this name"));
                }
                label.name = name;
            }
            if let Some(color) = patch.color {
                label.color = check_color(Some(&color))?;
            }
            tx.upsert_label(&label)?;
            self.log(
                tx,
                ctx,
                Entity {
                    kind: "label",
                    id: &label.id,
                    ticket_id: None,
                    project_id: label.project_id.as_deref(),
                },
                "label.updated",
                json!({ "name": label.name }),
            )?;
            Ok(label)
        })
    }

    pub fn delete_label(&self, ctx: &ActorCtx, id: &str) -> Result<()> {
        require_human(ctx, "delete a label")?;
        self.write(|tx| {
            let label = tx
                .labels()?
                .into_iter()
                .find(|l| l.id == id)
                .ok_or_else(|| Error::not_found(format!("label `{id}`")))?;
            tx.delete_label(id)?;
            self.log(
                tx,
                ctx,
                Entity {
                    kind: "label",
                    id,
                    ticket_id: None,
                    project_id: label.project_id.as_deref(),
                },
                "label.deleted",
                json!({ "name": label.name }),
            )?;
            Ok(())
        })
    }

    pub fn update_settings(&self, ctx: &ActorCtx, patch: SettingsPatch) -> Result<Settings> {
        require_human(ctx, "change the settings")?;
        self.write(|tx| {
            let mut settings = read_settings(tx)?;
            if let Some(dor) = patch.dor {
                settings.dor = dor;
            }
            if let Some(days) = patch.stale_ticket_days {
                if !(1..=365).contains(&days) {
                    return Err(Error::invalid("stale_ticket_days", "between 1 and 365"));
                }
                settings.stale_ticket_days = days;
            }
            if let Some(days) = patch.stale_project_days {
                if !(1..=365).contains(&days) {
                    return Err(Error::invalid("stale_project_days", "between 1 and 365"));
                }
                settings.stale_project_days = days;
            }
            if let Some(shortcut) = patch.capture_shortcut {
                settings.capture_shortcut = clean_text("capture_shortcut", &shortcut, 60, true)?;
            }
            if let Some(theme) = patch.theme {
                if !["system", "light", "dark"].contains(&theme.as_str()) {
                    return Err(Error::invalid("theme", "system, light or dark"));
                }
                settings.theme = theme;
            }
            if let Some(language) = patch.language {
                if !["system", "en", "fr"].contains(&language.as_str()) {
                    return Err(Error::invalid("language", "system, en or fr"));
                }
                settings.language = language;
            }
            write_settings(tx, &settings)?;
            self.log(
                tx,
                ctx,
                Entity::config("settings", "settings"),
                "settings.updated",
                json!({}),
            )?;
            Ok(settings)
        })
    }

    pub fn export_config(&self) -> Result<ConfigFile> {
        self.read(|tx| {
            Ok(ConfigFile {
                schema_version: CONFIG_SCHEMA_VERSION,
                statuses: tx.statuses()?,
                types: tx.ticket_types()?,
                custom_fields: tx.custom_fields()?,
                labels: tx.labels()?.into_iter().filter(|l| l.project_id.is_none()).collect(),
                settings: read_settings(tx)?,
            })
        })
    }

    /// Merges a `waypoint.config.json` into the workspace: entries are matched by id, then by name.
    pub fn import_config(&self, ctx: &ActorCtx, file: ConfigFile) -> Result<Configuration> {
        require_human(ctx, "import a configuration")?;
        if file.schema_version != CONFIG_SCHEMA_VERSION {
            return Err(Error::invalid(
                "schemaVersion",
                format!("this version reads schemaVersion {CONFIG_SCHEMA_VERSION}"),
            ));
        }
        for category in Category::ALL {
            let count = file
                .statuses
                .iter()
                .filter(|s| s.category == category && s.archived_at.is_none())
                .count() as u32;
            if count == 0 || count > LIMITS.statuses_per_category {
                return Err(Error::invalid(
                    "statuses",
                    format!(
                        "the category {} needs 1 to {} statuses",
                        category.as_str(),
                        LIMITS.statuses_per_category
                    ),
                ));
            }
        }
        if file.types.iter().filter(|t| t.archived_at.is_none()).count() as u32 > LIMITS.ticket_types
            || file.types.is_empty()
        {
            return Err(Error::invalid(
                "types",
                format!("1 to {} ticket types", LIMITS.ticket_types),
            ));
        }
        if file.custom_fields.iter().filter(|f| f.archived_at.is_none()).count() as u32 > LIMITS.active_custom_fields {
            return Err(Error::invalid(
                "custom_fields",
                format!("{} active custom fields at most", LIMITS.active_custom_fields),
            ));
        }
        let mut issues = crate::Issues::default();
        for status in &file.statuses {
            issues.check(
                is_valid_color(&status.color),
                "statuses",
                format!("bad color on `{}`", status.name),
            );
        }
        for field in &file.custom_fields {
            issues.check(
                is_valid_field_key(&field.key),
                "custom_fields",
                format!("bad key `{}`", field.key),
            );
        }
        issues.finish()?;
        self.write(|tx| {
            let existing = tx.statuses()?;
            for status in &file.statuses {
                let mut status = status.clone();
                if let Some(same) = existing
                    .iter()
                    .find(|s| s.id == status.id || (s.category == status.category && s.name == status.name))
                {
                    status.id = same.id.clone();
                }
                tx.upsert_status(&status)?;
            }
            let existing = tx.ticket_types()?;
            for kind in &file.types {
                let mut kind = kind.clone();
                if let Some(same) = existing.iter().find(|t| t.id == kind.id || t.name == kind.name) {
                    kind.id = same.id.clone();
                }
                tx.upsert_ticket_type(&kind)?;
            }
            let existing = tx.custom_fields()?;
            for field in &file.custom_fields {
                let mut field = field.clone();
                if let Some(same) = existing.iter().find(|f| f.id == field.id || f.key == field.key) {
                    if same.field_type != field.field_type && !tx.values_of_field(&same.id)?.is_empty() {
                        return Err(Error::Conflict(format!(
                            "the field `{}` holds values: its type cannot change",
                            field.key
                        )));
                    }
                    field.id = same.id.clone();
                }
                tx.upsert_custom_field(&field)?;
            }
            let existing = tx.labels()?;
            for label in file.labels.iter().filter(|l| l.project_id.is_none()) {
                let mut label = label.clone();
                if let Some(same) = existing
                    .iter()
                    .find(|l| l.project_id.is_none() && (l.id == label.id || l.name == label.name))
                {
                    label.id = same.id.clone();
                }
                tx.upsert_label(&label)?;
            }
            // A category must end with exactly one default status.
            let statuses = tx.statuses()?;
            for category in Category::ALL {
                let in_category: Vec<&Status> = statuses
                    .iter()
                    .filter(|s| s.category == category && s.archived_at.is_none())
                    .collect();
                let defaults = in_category.iter().filter(|s| s.is_default).count();
                if defaults != 1 {
                    for (index, status) in in_category.iter().enumerate() {
                        let mut status = (*status).clone();
                        status.is_default = index == 0;
                        tx.upsert_status(&status)?;
                    }
                }
            }
            write_settings(tx, &file.settings)?;
            self.log(
                tx,
                ctx,
                Entity::config("settings", "config"),
                "config.imported",
                json!({}),
            )?;
            Ok(())
        })?;
        self.configuration()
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
        let settings = Settings {
            language: if language.starts_with("fr") {
                "fr".into()
            } else {
                "en".into()
            },
            ..Settings::default()
        };
        write_settings(tx, &settings)?;
    }
    Ok(())
}

fn new_options(options: Vec<waypoint_api::NewSelectOption>) -> Result<Vec<SelectOption>> {
    let mut out: Vec<SelectOption> = Vec::new();
    for option in options {
        let name = clean_text("options", &option.name, 40, true)?;
        if out.iter().any(|o| o.name.to_lowercase() == name.to_lowercase()) {
            return Err(Error::invalid(
                "options",
                format!("the option `{name}` is listed twice"),
            ));
        }
        out.push(SelectOption {
            id: new_id(),
            name,
            color: check_color(option.color.as_deref())?,
        });
    }
    Ok(out)
}

fn check_type_ids(types: &[TicketType], type_ids: Vec<String>) -> Result<Vec<String>> {
    type_ids
        .into_iter()
        .map(|wanted| {
            types
                .iter()
                .find(|t| t.id == wanted || t.name.eq_ignore_ascii_case(&wanted))
                .map(|t| t.id.clone())
                .ok_or_else(|| Error::invalid("type_ids", format!("unknown ticket type `{wanted}`")))
        })
        .collect()
}

/// A handle from a display name: lower case, letters, digits and dashes.
pub(crate) fn handle_from(name: &str) -> String {
    let mut handle = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            handle.push(c);
        } else if !handle.ends_with('-') && !handle.is_empty() {
            handle.push('-');
        }
    }
    let handle = handle.trim_matches('-').chars().take(40).collect::<String>();
    if handle.is_empty() { "me".into() } else { handle }
}
