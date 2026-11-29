// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The custom fields, their options, and which ticket types they apply to.

use serde_json::{Value, json};
use waypoint_api::{CustomField, CustomFieldPatch, FieldType, NewCustomField, SelectOption, TicketType};

use super::{LIMITS, check_color, last_position};
use crate::rules::{is_valid_field_key, position};
use crate::service::{Entity, clean_text, require_human};
use crate::{ActorCtx, Error, Result, Workspace, new_id};

fn new_options(options: Vec<waypoint_api::NewSelectOption>) -> Result<Vec<SelectOption>> {
    let mut out: Vec<SelectOption> = Vec::new();
    for option in options {
        out.push(SelectOption {
            id: new_id(),
            name: clean_text("options", &option.name, 40, true)?,
            color: check_color(option.color.as_deref())?,
        });
    }
    check_option_names(&out, "options")?;
    Ok(out)
}

/// Two options a person cannot tell apart would make a value given by name ambiguous.
pub(super) fn check_option_names(options: &[SelectOption], field: &str) -> Result<()> {
    for (index, option) in options.iter().enumerate() {
        if options[..index]
            .iter()
            .any(|o| o.name.to_lowercase() == option.name.to_lowercase())
        {
            return Err(Error::invalid(
                field,
                format!("the option `{}` is listed twice", option.name),
            ));
        }
    }
    Ok(())
}

/// Whether a stored select or multi-select value names this option.
pub(super) fn holds_option(value: &Value, option_id: &str) -> bool {
    match value {
        Value::String(id) => id == option_id,
        Value::Array(ids) => ids.iter().any(|id| id == option_id),
        _ => false,
    }
}

/// A deleted field stays as an archive under a key of its own, which frees its key for a new field.
fn deleted_key(id: &str) -> String {
    format!("deleted_{}", id.replace('-', "_"))
}

/// A deleted field is gone for good: unlike an archived one, nothing brings it back.
pub(super) fn is_deleted(field: &CustomField) -> bool {
    field.key == deleted_key(&field.id)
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

impl Workspace {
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
            if is_deleted(&field) {
                return Err(Error::Conflict("this field was deleted: create a new one".into()));
            }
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
                check_option_names(&field.options, "rename_options")?;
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
                    if field.show_on_card
                        && fields
                            .iter()
                            .filter(|f| f.id != field.id && f.show_on_card && f.archived_at.is_none())
                            .count() as u32
                            >= LIMITS.fields_on_card
                    {
                        return Err(Error::invalid(
                            "show_on_card",
                            format!("{} fields on a card at most", LIMITS.fields_on_card),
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
            field.key = deleted_key(&field.id);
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
                .filter(|(_, value)| holds_option(value, option_id))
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
}
