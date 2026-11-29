// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Projects and their repositories. A project overrides almost nothing of the global configuration.

use serde_json::json;
use waypoint_api::{NewProject, NewRepository, Project, ProjectPatch, Repository, RepositoryPatch};

use super::{Entity, clean_text, find_project, require_human};
use crate::rules::{NAME_MAX, TEXT_MAX, is_valid_color, is_valid_project_key, ticket_key};
use crate::store::{ProjectRow, TicketQuery, Tx};
use crate::{ActorCtx, Error, Issues, Result, Workspace, new_id};

const PROJECT_COLORS: [&str; 8] = [
    "#0EA5E9", "#E11D48", "#8B5CF6", "#059669", "#F59E0B", "#18181B", "#DB2777", "#2563EB",
];

/// The checks of a repository, the same for a new project, an added repository and an edit. `others` may
/// hold every repository: only the ones of the same project count for the name.
fn check_repository(repository: &Repository, others: &[Repository], prefix: &str) -> Result<()> {
    let length = |text: &str| text.chars().count();
    let mut issues = Issues::default();
    issues.check(
        !repository.name.is_empty() && length(&repository.name) <= NAME_MAX,
        format!("{prefix}name"),
        "required, 80 characters at most",
    );
    issues.check(
        !others.iter().any(|r| {
            r.id != repository.id
                && r.project_id == repository.project_id
                && r.name.to_lowercase() == repository.name.to_lowercase()
        }),
        format!("{prefix}name"),
        "the project already has a repository with this name",
    );
    issues.check(
        length(&repository.remote_url) <= 2048,
        format!("{prefix}remote_url"),
        "2048 characters at most",
    );
    if let Some(path) = &repository.local_path {
        issues.check(
            length(path) <= 4096,
            format!("{prefix}local_path"),
            "4096 characters at most",
        );
    }
    issues.check(
        !repository.default_branch.is_empty() && length(&repository.default_branch) <= 200,
        format!("{prefix}default_branch"),
        "required, 200 characters at most",
    );
    issues.finish()
}

fn repository_from(project_id: &str, input: NewRepository) -> Repository {
    Repository {
        id: new_id(),
        project_id: project_id.to_owned(),
        name: input.name.trim().to_owned(),
        remote_url: input.remote_url.trim().to_owned(),
        local_path: input.local_path.map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()),
        default_branch: input
            .default_branch
            .map(|b| b.trim().to_owned())
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| "main".into()),
    }
}

impl Workspace {
    pub fn create_project(&self, ctx: &ActorCtx, input: NewProject) -> Result<Project> {
        let key = input.key.trim().to_ascii_uppercase();
        let mut issues = Issues::default();
        issues.check(is_valid_project_key(&key), "key", "2 to 6 capital letters");
        issues.check(
            !input.name.trim().is_empty() && input.name.trim().chars().count() <= NAME_MAX,
            "name",
            "required, 80 characters at most",
        );
        if let Some(color) = &input.color {
            issues.check(is_valid_color(color), "color", "expected a color #RRGGBB");
        }
        issues.finish()?;
        let description = clean_text(
            "description",
            input.description.as_deref().unwrap_or(""),
            TEXT_MAX,
            false,
        )?;
        let icon = clean_text("icon", input.icon.as_deref().unwrap_or("folder"), 40, true)?;
        let id = self.write(|tx| {
            let projects = tx.projects()?;
            // A former key keeps resolving to its tickets: it is never handed to another project.
            if projects.iter().any(|p| p.key == key) || !tx.key_alias_owners(&key)?.is_empty() {
                return Err(Error::invalid("key", format!("the key {key} is taken")));
            }
            let project = ProjectRow {
                id: new_id(),
                key: key.clone(),
                name: input.name.trim().to_owned(),
                description: description.clone(),
                color: input
                    .color
                    .map(|c| c.to_uppercase())
                    .unwrap_or_else(|| PROJECT_COLORS[projects.len() % PROJECT_COLORS.len()].into()),
                icon: icon.clone(),
                default_type_id: None,
                is_favorite: false,
                ticket_seq: 0,
                archived_at: None,
                created_at: self.now(),
            };
            tx.upsert_project(&project)?;
            let mut added: Vec<Repository> = Vec::new();
            for (index, repository) in input.repositories.iter().flatten().enumerate() {
                let repository = repository_from(&project.id, repository.clone());
                check_repository(&repository, &added, &format!("repositories[{index}]."))?;
                tx.upsert_repository(&repository)?;
                added.push(repository);
            }
            self.log(
                tx,
                ctx,
                Entity::project(&project),
                "project.created",
                json!({ "key": project.key, "name": project.name }),
            )?;
            Ok(project.id)
        })?;
        self.project_view(&id)
    }

    pub fn update_project(&self, ctx: &ActorCtx, key: &str, patch: ProjectPatch) -> Result<Project> {
        let id = self.write(|tx| {
            let mut project = find_project(tx, key)?;
            let mut changes = serde_json::Map::new();
            if let Some(new_key) = patch
                .key
                .map(|k| k.trim().to_ascii_uppercase())
                .filter(|k| *k != project.key)
            {
                require_human(ctx, "change a project key")?;
                if !is_valid_project_key(&new_key) {
                    return Err(Error::invalid("key", "2 to 6 capital letters"));
                }
                // A project may take back its own former key, never one whose old keys also lead elsewhere.
                let is_held_elsewhere = tx
                    .key_alias_owners(&new_key)?
                    .iter()
                    .any(|owner| owner.as_deref() != Some(project.id.as_str()));
                if tx.projects()?.iter().any(|p| p.key == new_key) || is_held_elsewhere {
                    return Err(Error::invalid("key", format!("the key {new_key} is taken")));
                }
                let query = TicketQuery {
                    project_id: Some(project.id.clone()),
                    include_deleted: true,
                    ..Default::default()
                };
                let rows = tx.list_tickets(&query)?;
                // A ticket that came here from a project of that key holds an alias `KEY-n`; under the new key,
                // `KEY-n` would name whichever ticket has the number n here, not the one the old link meant.
                let prefix = format!("{new_key}-");
                for row in &rows {
                    for alias in tx.aliases(&row.ticket.id)? {
                        if alias
                            .strip_prefix(&prefix)
                            .is_some_and(|number| number != row.ticket.number.to_string())
                        {
                            return Err(Error::invalid(
                                "key",
                                format!("the key {new_key} is taken: the old key {alias} would lead to another ticket"),
                            ));
                        }
                    }
                }
                // Old keys keep resolving: every ticket gets an alias under the former project key.
                for row in rows {
                    tx.insert_alias(&ticket_key(Some(&project.key), row.ticket.number), &row.ticket.id)?;
                }
                changes.insert("key".into(), json!({ "from": project.key, "to": new_key }));
                project.key = new_key;
            }
            if let Some(name) = patch.name {
                let name = clean_text("name", &name, NAME_MAX, true)?;
                if name != project.name {
                    changes.insert("name".into(), json!(name));
                    project.name = name;
                }
            }
            if let Some(description) = patch.description {
                let description = clean_text("description", &description, TEXT_MAX, false)?;
                if description != project.description {
                    changes.insert("description".into(), json!(true));
                    project.description = description;
                }
            }
            // The appearance and the defaults leave no detail in the entry, but they still change the project.
            let mut is_changed = false;
            if let Some(color) = patch.color {
                if !is_valid_color(&color) {
                    return Err(Error::invalid("color", "expected a color #RRGGBB"));
                }
                is_changed |= replace_if_new(&mut project.color, color.to_uppercase());
            }
            if let Some(icon) = patch.icon {
                is_changed |= replace_if_new(&mut project.icon, clean_text("icon", &icon, 40, true)?);
            }
            if let Some(default_type) = patch.default_type_id {
                let default_type = match default_type {
                    Some(wanted) => Some(crate::Loaded::load(tx)?.resolve_type(&wanted)?.id.clone()),
                    None => None,
                };
                is_changed |= replace_if_new(&mut project.default_type_id, default_type);
            }
            if let Some(is_favorite) = patch.is_favorite {
                is_changed |= replace_if_new(&mut project.is_favorite, is_favorite);
            }
            // An empty or idle patch writes nothing: the history only tells what happened.
            if is_changed || !changes.is_empty() {
                tx.upsert_project(&project)?;
                self.log(
                    tx,
                    ctx,
                    Entity::project(&project),
                    "project.updated",
                    serde_json::Value::Object(changes),
                )?;
            }
            Ok(project.id)
        })?;
        self.project_view(&id)
    }

    pub fn archive_project(&self, ctx: &ActorCtx, key: &str, archived: bool) -> Result<Project> {
        require_human(ctx, "archive a project")?;
        let id = self.write(|tx| {
            let mut project = find_project(tx, key)?;
            // Asked twice, the second asks nothing: the history tells only real changes.
            if project.archived_at.is_some() == archived {
                return Ok(project.id);
            }
            project.archived_at = if archived {
                project.archived_at.or_else(|| Some(self.now()))
            } else {
                None
            };
            tx.upsert_project(&project)?;
            self.log(
                tx,
                ctx,
                Entity::project(&project),
                if archived {
                    "project.archived"
                } else {
                    "project.restored"
                },
                json!({}),
            )?;
            Ok(project.id)
        })?;
        self.project_view(&id)
    }

    pub fn add_repository(&self, ctx: &ActorCtx, project: &str, input: NewRepository) -> Result<Repository> {
        self.write(|tx| {
            let project = find_project(tx, project)?;
            let repository = repository_from(&project.id, input.clone());
            check_repository(&repository, &tx.repositories()?, "")?;
            tx.upsert_repository(&repository)?;
            self.log(
                tx,
                ctx,
                Entity::project(&project),
                "repository.added",
                json!({ "name": repository.name }),
            )?;
            Ok(repository)
        })
    }

    pub fn update_repository(&self, ctx: &ActorCtx, id: &str, patch: RepositoryPatch) -> Result<Repository> {
        self.write(|tx| {
            let repositories = tx.repositories()?;
            let mut repository = repositories
                .iter()
                .find(|r| r.id == id)
                .cloned()
                .ok_or_else(|| Error::not_found(format!("repository `{id}`")))?;
            if let Some(name) = &patch.name {
                repository.name = name.trim().to_owned();
            }
            if let Some(url) = &patch.remote_url {
                repository.remote_url = url.trim().to_owned();
            }
            if let Some(path) = &patch.local_path {
                repository.local_path = path
                    .as_deref()
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .map(str::to_owned);
            }
            if let Some(branch) = &patch.default_branch {
                repository.default_branch = branch.trim().to_owned();
            }
            check_repository(&repository, &repositories, "")?;
            tx.upsert_repository(&repository)?;
            let project = find_project(tx, &repository.project_id)?;
            self.log(
                tx,
                ctx,
                Entity::project(&project),
                "repository.updated",
                json!({ "name": repository.name }),
            )?;
            Ok(repository)
        })
    }

    /// Removes a repository; the tickets that targeted it lose their target.
    pub fn remove_repository(&self, ctx: &ActorCtx, id: &str) -> Result<()> {
        require_human(ctx, "remove a repository")?;
        self.write(|tx| {
            let repository = tx
                .repositories()?
                .into_iter()
                .find(|r| r.id == id)
                .ok_or_else(|| Error::not_found(format!("repository `{id}`")))?;
            let query = TicketQuery {
                repository_id: Some(id.to_owned()),
                include_deleted: true,
                ..Default::default()
            };
            for row in tx.list_tickets(&query)? {
                let mut ticket = row.ticket;
                ticket.repository_id = None;
                tx.update_ticket(&ticket)?;
            }
            tx.delete_repository(id)?;
            let project = find_project(tx, &repository.project_id)?;
            self.log(
                tx,
                ctx,
                Entity::project(&project),
                "repository.removed",
                json!({ "name": repository.name }),
            )?;
            Ok(())
        })
    }
}

pub(crate) fn project_has_repositories(tx: &dyn Tx, project_id: &str) -> Result<bool> {
    Ok(tx.repositories()?.iter().any(|r| r.project_id == project_id))
}

/// Puts `value` in `slot` and says whether it differed.
fn replace_if_new<T: PartialEq>(slot: &mut T, value: T) -> bool {
    let is_new = *slot != value;
    *slot = value;
    is_new
}
