// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The activity: the history of a ticket, the feed since an entry, the last work of each actor.

use std::collections::HashMap;

use waypoint_api::{Activity, ActivityEvent, ActorActivity};

use crate::service::find_ticket_any;
use crate::store::ActivityRow;
use crate::{Loaded, Result, Workspace, actor_ref};

impl Workspace {
    fn activity_view(loaded: &Loaded, row: ActivityRow) -> Activity {
        Activity {
            actor: actor_ref(&loaded.actors, &row.actor_id),
            id: row.id,
            entity_type: row.entity_type,
            entity_id: row.entity_id,
            ticket_id: row.ticket_id,
            project_id: row.project_id,
            kind: row.kind,
            payload: row.payload,
            created_at: row.created_at,
        }
    }

    /// The history of a ticket, oldest first: comments and events, each with its actor.
    pub fn ticket_activity(&self, key: &str) -> Result<Vec<Activity>> {
        self.read(|tx| {
            let loaded = Loaded::load(tx)?;
            let ticket = find_ticket_any(tx, key)?;
            Ok(tx
                .ticket_activity(&ticket.id)?
                .into_iter()
                .map(|row| Self::activity_view(&loaded, row))
                .collect())
        })
    }

    /// The entries written after `after_id`, so a client refreshes only what changed.
    pub fn activity_since(&self, after_id: i64, limit: u32) -> Result<Vec<ActivityEvent>> {
        self.read(|tx| {
            Ok(tx
                .activity_since(after_id, limit.clamp(1, 5000))?
                .into_iter()
                .map(|row| ActivityEvent {
                    id: row.id,
                    entity_type: row.entity_type,
                    entity_id: row.entity_id,
                    ticket_id: row.ticket_id,
                    project_id: row.project_id,
                    kind: row.kind,
                })
                .collect())
        })
    }

    pub fn last_activity_id(&self) -> Result<i64> {
        self.read(|tx| tx.last_activity_id())
    }

    pub fn actor_activity(&self) -> Result<Vec<ActorActivity>> {
        self.read(|tx| {
            let stats: HashMap<String, (u32, String)> = tx
                .activity_per_actor()?
                .into_iter()
                .map(|(id, n, last)| (id, (n, last)))
                .collect();
            let mut out: Vec<ActorActivity> = tx
                .actors()?
                .into_iter()
                .map(|actor| {
                    let (actions, last) = stats
                        .get(&actor.id)
                        .cloned()
                        .map_or((0, None), |(n, last)| (n, Some(last)));
                    ActorActivity {
                        actor,
                        actions,
                        last_seen_at: last,
                    }
                })
                .collect();
            out.sort_by(|a, b| b.last_seen_at.cmp(&a.last_seen_at));
            Ok(out)
        })
    }
}
