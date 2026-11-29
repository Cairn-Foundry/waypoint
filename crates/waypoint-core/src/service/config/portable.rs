// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The portable configuration file: export it from one workspace, merge it into another.

use serde_json::json;
use waypoint_api::{Category, ConfigFile, Configuration, CustomField, Status, TicketType};

use super::settings::checked_settings;
use super::{CONFIG_SCHEMA_VERSION, LIMITS, read_settings, write_settings};
use crate::rules::{is_valid_color, is_valid_field_key};
use crate::service::{Entity, require_human};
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
    pub fn import_config(&self, ctx: &ActorCtx, file: ConfigFile) -> Result<Configuration> {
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
                    let is_moved = same.category != status.category;
                    let is_archived = same.archived_at.is_none() && status.archived_at.is_some();
                    if is_moved || is_archived {
                        let held = tx
                            .list_tickets(&crate::store::TicketQuery {
                                status_id: Some(same.id.clone()),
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
            check_limits(&tx.statuses()?, &tx.ticket_types()?, &tx.custom_fields()?)?;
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
    Ok(())
}
