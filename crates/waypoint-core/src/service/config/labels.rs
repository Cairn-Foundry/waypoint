// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The labels every project shares.

use serde_json::json;
use waypoint_api::{Label, LabelPatch, NewLabel};

use super::check_color;
use crate::service::{Entity, clean_text, find_project, require_human};
use crate::store::Tx;
use crate::{ActorCtx, Error, Result, Workspace, new_id};

impl Workspace {
    /// Labels are configuration every member shares: only a person manages them. A ticket of an
    /// administrator may still name a new label of its project, which `insert_label` creates on the way.
    pub fn create_label(&self, ctx: &ActorCtx, input: NewLabel) -> Result<Label> {
        require_human(ctx, "change the labels")?;
        self.write(|tx| {
            let project_id = match input.project.as_deref() {
                Some(project) => Some(find_project(tx, project)?.id),
                None => None,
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
        require_human(ctx, "change the labels")?;
        self.write(|tx| {
            let labels = tx.labels()?;
            let mut label = labels
                .iter()
                .find(|l| l.id == id)
                .cloned()
                .ok_or_else(|| Error::not_found(format!("label `{id}`")))?;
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
}
