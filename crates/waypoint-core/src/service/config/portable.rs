// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The portable configuration file: export it from one workspace, merge it into another.

use std::collections::HashMap;

use serde_json::json;
use waypoint_api::{Category, ConfigFile, Configuration, CustomField, FieldType, Status, TicketType};

use super::fields::{check_option_names, holds_option, is_deleted};
use super::settings::checked_settings;
use super::{CONFIG_SCHEMA_VERSION, LIMITS, check_color, read_settings, write_settings};
use crate::rules::{is_valid_color, is_valid_field_key, position};
use crate::service::{Entity, clean_text, require_human};
use crate::{ActorCtx, Error, Result, Workspace};

impl Workspace {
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
    pub fn import_config(&self, ctx: &ActorCtx, mut file: ConfigFile) -> Result<Configuration> {
        require_human(ctx, "import a configuration")?;
        if file.schema_version != CONFIG_SCHEMA_VERSION {
            return Err(Error::invalid(
                "schemaVersion",
                format!("this version reads schemaVersion {CONFIG_SCHEMA_VERSION}"),
            ));
        }
        check_limits(&file.statuses, &file.types, &file.custom_fields)?;
        let settings = checked_settings(file.settings.clone())?;
        let mut issues = crate::Issues::default();
        // The checks of a creation: a file is edited by hand as often as it is exported.
        for status in &mut file.statuses {
            check_name(&mut issues, "statuses", &status.name, 40);
            check_entry_color(&mut issues, "statuses", &status.name, &mut status.color);
            check_position(&mut issues, "statuses", &status.name, &status.position);
        }
        for kind in &mut file.types {
            check_name(&mut issues, "types", &kind.name, 40);
            check_entry_color(&mut issues, "types", &kind.name, &mut kind.color);
            check_position(&mut issues, "types", &kind.name, &kind.position);
            issues.check(
                clean_text("icon", &kind.icon, 40, true).is_ok_and(|icon| icon == kind.icon),
                "types",
                format!("the icon of `{}` needs 1 to 40 characters", kind.name),
            );
            issues.check(
                clean_text("template", &kind.template, 20_000, false).is_ok(),
                "types",
                format!("the template of `{}` takes 20000 characters at most", kind.name),
            );
        }
        for label in file.labels.iter_mut().filter(|l| l.project_id.is_none()) {
            check_name(&mut issues, "labels", &label.name, 40);
            check_entry_color(&mut issues, "labels", &label.name, &mut label.color);
        }
        for (index, field) in file.custom_fields.iter().enumerate() {
            issues.check(
                is_valid_field_key(&field.key),
                "custom_fields",
                format!("bad key `{}`", field.key),
            );
            issues.check(
                !file.custom_fields[..index].iter().any(|f| f.key == field.key),
                "custom_fields",
                format!("the key `{}` is listed twice", field.key),
            );
            check_name(&mut issues, "custom_fields", &field.name, 40);
            check_position(&mut issues, "custom_fields", &field.key, &field.position);
            // The same options a creation would accept.
            if matches!(field.field_type, FieldType::Select | FieldType::MultiSelect) {
                issues.check(
                    !field.options.is_empty(),
                    "custom_fields",
                    format!("the select field `{}` needs at least one option", field.key),
                );
            }
            for (index, option) in field.options.iter().enumerate() {
                let name = option.name.trim();
                issues.check(
                    !name.is_empty() && name == option.name && name.chars().count() <= 40,
                    "custom_fields",
                    format!("an option of `{}` needs a name of 40 characters at most", field.key),
                );
                issues.check(
                    is_valid_color(&option.color),
                    "custom_fields",
                    format!("bad color on the option `{}` of `{}`", option.name, field.key),
                );
                issues.check(
                    !option.id.is_empty() && !field.options[..index].iter().any(|o| o.id == option.id),
                    "custom_fields",
                    format!("the option ids of `{}` repeat", field.key),
                );
            }
            if let Err(Error::Validation(found)) = check_option_names(&field.options, "custom_fields") {
                for issue in found {
                    issues.push(issue.field, format!("{} in `{}`", issue.message, field.key));
                }
            }
        }
        issues.finish()?;
        self.write(|tx| {
            let existing = tx.statuses()?;
            for status in &file.statuses {
                let mut status = status.clone();
                if let Some(same) = find_same(
                    &existing,
                    |s| s.id == status.id,
                    |s| s.category == status.category && same_name(&s.name, &status.name),
                ) {
                    let is_moved = same.category != status.category;
                    let is_archived = same.archived_at.is_none() && status.archived_at.is_some();
                    if is_moved || is_archived {
                        let held = tx
                            .list_tickets(&crate::store::TicketQuery {
                                status_id: Some(same.id.clone()),
                                // A trashed ticket comes back to its status: it holds it too.
                                include_deleted: true,
                                ..Default::default()
                            })?
                            .len();
                        if held > 0 {
                            return Err(Error::Conflict(format!(
                                "{held} tickets are in the status `{}`: move them before changing its category or archiving it",
                                same.name
                            )));
                        }
                    }
                    status.id = same.id.clone();
                }
                tx.upsert_status(&status)?;
            }
            let existing = tx.ticket_types()?;
            // The fields of the file name its types by the ids of the other workspace.
            let mut type_ids: HashMap<String, String> =
                existing.iter().map(|t| (t.id.clone(), t.id.clone())).collect();
            for in_file in &file.types {
                let mut kind = in_file.clone();
                if let Some(same) = find_same(&existing, |t| t.id == kind.id, |t| same_name(&t.name, &kind.name)) {
                    kind.id = same.id.clone();
                }
                type_ids.insert(in_file.id.clone(), kind.id.clone());
                tx.upsert_ticket_type(&kind)?;
            }
            let existing = tx.custom_fields()?;
            for field in &file.custom_fields {
                let mut field = field.clone();
                let named = !field.type_ids.is_empty();
                let mut local: Vec<String> = Vec::new();
                for id in field.type_ids.iter().filter_map(|id| type_ids.get(id)) {
                    if !local.contains(id) {
                        local.push(id.clone());
                    }
                }
                // No type at all means every type: a field meant for some types never widens to all of them.
                if named && local.is_empty() {
                    return Err(Error::invalid(
                        "custom_fields",
                        format!("the field `{}` names no known ticket type", field.key),
                    ));
                }
                field.type_ids = local;
                if let Some(same) = find_same(&existing, |f| f.id == field.id, |f| f.key == field.key) {
                    if is_deleted(same) {
                        continue;
                    }
                    let values = tx.values_of_field(&same.id)?;
                    if same.field_type != field.field_type && !values.is_empty() {
                        return Err(Error::Conflict(format!(
                            "the field `{}` holds values: its type cannot change",
                            field.key
                        )));
                    }
                    // A field deleted in the other workspace may hold values here: it is only archived, as
                    // `delete_custom_field` would refuse to delete it.
                    if is_deleted(&field) && !values.is_empty() {
                        field.key = same.key.clone();
                    }
                    field.id = same.id.clone();
                    merge_options(same, &mut field);
                    // Tickets hold option ids: an option that still has tickets may not disappear.
                    if let Some(lost) = same.options.iter().find(|old| {
                        !field.options.iter().any(|o| o.id == old.id)
                            && values.iter().any(|(_, value)| holds_option(value, &old.id))
                    }) {
                        return Err(Error::Conflict(format!(
                            "tickets hold the option `{}` of `{}`: keep it in the file or remove it first",
                            lost.name, field.key
                        )));
                    }
                }
                tx.upsert_custom_field(&field)?;
            }
            let existing: Vec<_> = tx.labels()?.into_iter().filter(|l| l.project_id.is_none()).collect();
            for label in file.labels.iter().filter(|l| l.project_id.is_none()) {
                let mut label = label.clone();
                if let Some(same) = find_same(&existing, |l| l.id == label.id, |l| same_name(&l.name, &label.name)) {
                    label.id = same.id.clone();
                }
                tx.upsert_label(&label)?;
            }
            check_limits(&tx.statuses()?, &tx.ticket_types()?, &tx.custom_fields()?)?;
            // Names a person could not tell apart, as a creation refuses them, once the file is merged in.
            let statuses = tx.statuses()?;
            check_unique_names(
                "statuses",
                statuses.iter().filter(|s| s.archived_at.is_none()).map(|s| &s.name),
            )?;
            let types = tx.ticket_types()?;
            check_unique_names(
                "types",
                types.iter().filter(|t| t.archived_at.is_none()).map(|t| &t.name),
            )?;
            let labels = tx.labels()?;
            check_unique_names(
                "labels",
                labels.iter().filter(|l| l.project_id.is_none()).map(|l| &l.name),
            )?;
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
            write_settings(tx, &settings)?;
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

/// Gives each option of an imported field the id of the option it stands for in the workspace, matched by
/// id then by name, so the values tickets already hold keep pointing at it.
fn merge_options(existing: &CustomField, imported: &mut CustomField) {
    let mut ids: Vec<Option<String>> = imported
        .options
        .iter()
        .map(|option| {
            existing
                .options
                .iter()
                .find(|o| o.id == option.id)
                .map(|o| o.id.clone())
        })
        .collect();
    for (index, option) in imported.options.iter().enumerate() {
        if ids[index].is_none() {
            ids[index] = existing
                .options
                .iter()
                .find(|o| o.name.to_lowercase() == option.name.to_lowercase() && !ids.contains(&Some(o.id.clone())))
                .map(|o| o.id.clone());
        }
    }
    for (option, id) in imported.options.iter_mut().zip(ids) {
        if let Some(id) = id {
            option.id = id;
        }
    }
}

/// The limits of the configuration, held by the file and again by the workspace it is merged into.
fn check_limits(statuses: &[Status], types: &[TicketType], fields: &[CustomField]) -> Result<()> {
    for category in Category::ALL {
        let count = statuses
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
    let active_types = types.iter().filter(|t| t.archived_at.is_none()).count() as u32;
    if active_types == 0 || active_types > LIMITS.ticket_types {
        return Err(Error::invalid(
            "types",
            format!("1 to {} ticket types", LIMITS.ticket_types),
        ));
    }
    if fields.iter().filter(|f| f.archived_at.is_none()).count() as u32 > LIMITS.active_custom_fields {
        return Err(Error::invalid(
            "custom_fields",
            format!("{} active custom fields at most", LIMITS.active_custom_fields),
        ));
    }
    if fields
        .iter()
        .filter(|f| f.archived_at.is_none() && f.show_on_card)
        .count() as u32
        > LIMITS.fields_on_card
    {
        return Err(Error::invalid(
            "custom_fields",
            format!("{} fields on a card at most", LIMITS.fields_on_card),
        ));
    }
    Ok(())
}

/// The entry of the workspace an imported one stands for: by id first, so an entry renamed in the file never
/// lands on the namesake of another.
fn find_same<T>(existing: &[T], is_same_id: impl Fn(&T) -> bool, is_namesake: impl Fn(&T) -> bool) -> Option<&T> {
    existing
        .iter()
        .find(|e| is_same_id(e))
        .or_else(|| existing.iter().find(|e| is_namesake(e)))
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// A name as a creation leaves it: trimmed, present, `max` characters at most.
fn check_name(issues: &mut crate::Issues, section: &str, name: &str, max: usize) {
    issues.check(
        clean_text("name", name, max, true).is_ok_and(|clean| clean == name),
        section,
        format!("the name `{name}` needs 1 to {max} characters, without surrounding spaces"),
    );
}

/// Checks a colour and writes it in the upper case a creation stores.
fn check_entry_color(issues: &mut crate::Issues, section: &str, name: &str, color: &mut String) {
    match check_color(Some(color)) {
        Ok(clean) => *color = clean,
        Err(_) => issues.push(section, format!("bad color on `{name}`")),
    }
}

/// An order key the board can always insert around: anything else would sort wrong or break a later move.
fn check_position(issues: &mut crate::Issues, section: &str, name: &str, key: &str) {
    issues.check(position::is_valid(key), section, format!("bad position on `{name}`"));
}

fn check_unique_names<'a>(section: &str, names: impl Iterator<Item = &'a String>) -> Result<()> {
    let mut seen: Vec<String> = Vec::new();
    for name in names {
        let lower = name.to_lowercase();
        if seen.contains(&lower) {
            return Err(Error::invalid(section, format!("the name `{name}` is used twice")));
        }
        seen.push(lower);
    }
    Ok(())
}
