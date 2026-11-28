// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The settings of the workspace: Definition of Ready, stagnation, capture shortcut, theme, language.

use serde_json::json;
use waypoint_api::{Settings, SettingsPatch};

use super::{read_settings, write_settings};
use crate::service::{Entity, clean_text, require_human};
use crate::{ActorCtx, Error, Result, Workspace};

impl Workspace {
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
}
