// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The read models of projects and milestones, with their counts and progress.

use std::collections::HashSet;

use waypoint_api::{Milestone, Project, ProjectDetail};

use super::ProjectContext;
use crate::service::find_project;
use crate::store::ProjectRow;
use crate::{Error, Loaded, Result, Workspace};

impl Workspace {
    pub(crate) fn project_view(&self, id: &str) -> Result<Project> {
        self.read(|tx| {
            let loaded = Loaded::load(tx)?;
            let row = find_project(tx, id)?;
            Ok(self.build_project(&ProjectContext::load(tx)?, &loaded, row))
        })
    }

    /// Projects, favorites first then by name; archived ones only on request.
    pub fn list_projects(&self, include_archived: bool) -> Result<Vec<Project>> {
        self.read(|tx| {
            let loaded = Loaded::load(tx)?;
            let context = ProjectContext::load(tx)?;
            let mut rows: Vec<ProjectRow> = tx
                .projects()?
                .into_iter()
                .filter(|p| include_archived || p.archived_at.is_none())
                .collect();
            rows.sort_by(|a, b| {
                b.is_favorite
                    .cmp(&a.is_favorite)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            Ok(rows
                .into_iter()
                .map(|row| self.build_project(&context, &loaded, row))
                .collect())
        })
    }

    pub fn get_project(&self, key: &str) -> Result<ProjectDetail> {
        self.read(|tx| {
            let loaded = Loaded::load(tx)?;
            let context = ProjectContext::load(tx)?;
            let projects = tx.projects()?;
            let row = find_project(tx, key)?;
            let mut milestones: Vec<Milestone> = tx
                .milestones(Some(&row.id))?
                .into_iter()
                .map(|m| self.build_milestone(&context, &projects, m))
                .collect();
            milestones.sort_by(|a, b| a.position.cmp(&b.position));
            let labels = loaded
                .labels
                .iter()
                .filter(|l| l.project_id.is_none() || l.project_id.as_deref() == Some(row.id.as_str()))
                .cloned()
                .collect();
            Ok(ProjectDetail {
                project: self.build_project(&context, &loaded, row),
                milestones,
                labels,
            })
        })
    }

    pub(crate) fn milestone_view(&self, id: &str) -> Result<Milestone> {
        self.read(|tx| {
            let row = tx
                .milestones(None)?
                .into_iter()
                .find(|m| m.id == id)
                .ok_or_else(|| Error::not_found(format!("milestone `{id}`")))?;
            Ok(self.build_milestone(&ProjectContext::load(tx)?, &tx.projects()?, row))
        })
    }

    /// Milestones of one project or of all, in their order; archived ones and those of archived projects left out.
    pub fn list_milestones(&self, project: Option<&str>) -> Result<Vec<Milestone>> {
        self.read(|tx| {
            let projects = tx.projects()?;
            let project_id = match project {
                Some(key) => Some(find_project(tx, key)?.id),
                None => None,
            };
            let live: HashSet<&str> = projects
                .iter()
                .filter(|p| p.archived_at.is_none())
                .map(|p| p.id.as_str())
                .collect();
            let context = ProjectContext::load(tx)?;
            let mut milestones: Vec<Milestone> = tx
                .milestones(project_id.as_deref())?
                .into_iter()
                .filter(|m| m.archived_at.is_none() && (project_id.is_some() || live.contains(m.project_id.as_str())))
                .map(|m| self.build_milestone(&context, &projects, m))
                .collect();
            milestones.sort_by(|a, b| {
                a.project_key
                    .cmp(&b.project_key)
                    .then_with(|| a.position.cmp(&b.position))
            });
            Ok(milestones)
        })
    }
}
