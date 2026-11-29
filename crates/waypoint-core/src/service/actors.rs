// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Actors: the local human and every MCP client, recorded on first contact, and what each person chose.

use serde_json::json;
use waypoint_api::{Actor, ActorKind, Preferences, PreferencesPatch};

use super::config::{FALLBACK_HANDLE, handle_from, is_hashed_handle};
use super::{Entity, require_human};
use crate::rules::NAME_MAX;
use crate::store::Tx;
use crate::{ActorCtx, Error, Result, Workspace, new_id};

impl Workspace {
    /// Records a new actor with its entry in the history, attributed to itself: nobody else brought it.
    pub(super) fn insert_new_actor(&self, tx: &mut dyn Tx, actor: &Actor) -> Result<()> {
        tx.insert_actor(actor)?;
        let ctx = ActorCtx {
            actor_id: actor.id.clone(),
            kind: actor.kind,
            is_admin: false,
        };
        self.log(
            tx,
            &ctx,
            Entity::config("actor", &actor.id),
            "actor.created",
            json!({ "handle": actor.handle, "kind": actor.kind }),
        )
    }

    pub fn actors(&self) -> Result<Vec<Actor>> {
        self.read(|tx| tx.actors())
    }

    /// The context of the local human, created by [`Workspace::initialize`].
    pub fn human_ctx(&self) -> Result<ActorCtx> {
        let human = self
            .read(|tx| tx.actors())?
            .into_iter()
            .find(|actor| actor.kind == ActorKind::Human);
        human
            .map(|actor| ActorCtx {
                actor_id: actor.id,
                kind: ActorKind::Human,
                is_admin: true,
            })
            .ok_or_else(|| Error::Conflict("the workspace is not initialized".into()))
    }

    /// Records a new human member, for the entry points that manage people themselves (the server).
    /// The handle is final: lower case letters, digits and dashes, unused by any actor.
    pub fn create_human(&self, handle: &str, display_name: &str) -> Result<Actor> {
        let handle = handle.trim();
        if handle.is_empty() || handle.len() > 40 || handle_from(handle) != handle {
            return Err(Error::invalid(
                "handle",
                "lower case letters, digits and dashes, 40 at most",
            ));
        }
        let display_name = super::clean_text("display_name", display_name, NAME_MAX, true)?;
        self.write(|tx| {
            if tx.actors()?.iter().any(|actor| actor.handle == handle) {
                return Err(Error::invalid("handle", format!("the handle {handle} is taken")));
            }
            let actor = Actor {
                id: new_id(),
                kind: ActorKind::Human,
                handle: handle.to_owned(),
                display_name: display_name.clone(),
                created_at: self.now(),
            };
            self.insert_new_actor(tx, &actor)?;
            Ok(actor)
        })
    }

    /// The agent actor of an MCP client, by its name; created the first time the name is seen.
    pub fn ensure_agent(&self, name: &str) -> Result<ActorCtx> {
        let base = handle_from(name);
        let display_name: String = name.trim().chars().take(NAME_MAX).collect();
        self.write(|tx| {
            let actors = tx.actors()?;
            // An agent recorded when such a name still fell back to `me` keeps its actor and its history.
            let legacy = actors.iter().find(|actor| {
                actor.kind == ActorKind::Agent
                    && actor.display_name == display_name
                    && (actor.handle == FALLBACK_HANDLE
                        || actor.handle.starts_with(&format!("{FALLBACK_HANDLE}-agent")))
            });
            if is_hashed_handle(name)
                && let Some(actor) = legacy
            {
                return Ok(ActorCtx {
                    actor_id: actor.id.clone(),
                    kind: ActorKind::Agent,
                    is_admin: false,
                });
            }
            // A client named like a person never borrows their rights: it takes the first handle of the
            // series `name`, `name-agent`, `name-agent-2`... that no person holds, the same on every call.
            let mut handle = base.clone();
            for n in 1.. {
                match actors.iter().find(|actor| actor.handle == handle) {
                    Some(actor) if actor.kind == ActorKind::Human => {
                        handle = if n == 1 {
                            format!("{base}-agent")
                        } else {
                            format!("{base}-agent-{n}")
                        };
                    }
                    Some(actor) => {
                        return Ok(ActorCtx {
                            actor_id: actor.id.clone(),
                            kind: ActorKind::Agent,
                            is_admin: false,
                        });
                    }
                    None => break,
                }
            }
            let actor = Actor {
                id: new_id(),
                kind: ActorKind::Agent,
                handle: handle.clone(),
                display_name: if display_name.is_empty() {
                    handle.clone()
                } else {
                    display_name.clone()
                },
                created_at: self.now(),
            };
            self.insert_new_actor(tx, &actor)?;
            Ok(ActorCtx {
                actor_id: actor.id,
                kind: ActorKind::Agent,
                is_admin: false,
            })
        })
    }

    /// Renames an actor; the handle follows the name for the local human only if asked.
    /// The actor the caller acts as: the person signed in on a server, the local human on the desktop.
    pub fn current_actor(&self, ctx: &ActorCtx) -> Result<Actor> {
        self.actors()?
            .into_iter()
            .find(|actor| actor.id == ctx.actor_id)
            .ok_or_else(|| Error::not_found(format!("actor `{}`", ctx.actor_id)))
    }

    pub fn rename_actor(&self, ctx: &ActorCtx, id: &str, display_name: &str) -> Result<Actor> {
        super::require_human(ctx, "rename an actor")?;
        let display_name = super::clean_text("display_name", display_name, NAME_MAX, true)?;
        self.write(|tx| {
            let mut actor = tx
                .actors()?
                .into_iter()
                .find(|actor| actor.id == id)
                .ok_or_else(|| Error::not_found(format!("actor `{id}`")))?;
            let previous = std::mem::replace(&mut actor.display_name, display_name);
            tx.insert_actor(&actor)?;
            self.log(
                tx,
                ctx,
                Entity::config("actor", &actor.id),
                "actor.renamed",
                json!({ "from": previous, "to": actor.display_name }),
            )?;
            Ok(actor)
        })
    }

    /// The theme and the language of the caller; whoever never chose follows the system.
    pub fn my_preferences(&self, ctx: &ActorCtx) -> Result<Preferences> {
        self.read(|tx| Ok(tx.preferences(&ctx.actor_id)?.unwrap_or_default()))
    }

    /// Changes the preferences of the caller, and only theirs: the row is the one of `ctx`, never one
    /// named by the params, so a member of a server cannot reach the choice of another.
    pub fn update_my_preferences(&self, ctx: &ActorCtx, patch: PreferencesPatch) -> Result<Preferences> {
        require_human(ctx, "change the preferences")?;
        if let Some(theme) = &patch.theme
            && !THEMES.contains(&theme.as_str())
        {
            return Err(Error::invalid("theme", "system, light or dark"));
        }
        if let Some(language) = &patch.language
            && !LANGUAGES.contains(&language.as_str())
        {
            return Err(Error::invalid("language", "system, en or fr"));
        }
        self.write(|tx| {
            if !tx.actors()?.iter().any(|actor| actor.id == ctx.actor_id) {
                return Err(Error::not_found(format!("actor `{}`", ctx.actor_id)));
            }
            let mut preferences = tx.preferences(&ctx.actor_id)?.unwrap_or_default();
            if let Some(theme) = &patch.theme {
                preferences.theme.clone_from(theme);
            }
            if let Some(language) = &patch.language {
                preferences.language.clone_from(language);
            }
            tx.set_preferences(&ctx.actor_id, &preferences)?;
            self.log(
                tx,
                ctx,
                Entity::config("actor", &ctx.actor_id),
                "actor.preferences_updated",
                json!({ "theme": preferences.theme, "language": preferences.language }),
            )?;
            Ok(preferences)
        })
    }
}

const THEMES: [&str; 3] = ["system", "light", "dark"];
const LANGUAGES: [&str; 3] = ["system", "en", "fr"];
