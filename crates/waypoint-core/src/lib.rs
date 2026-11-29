// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The domain of Waypoint: every rule lives here, every entry point (desktop, MCP, CLI, server) calls it.

use std::sync::Arc;

use chrono::{DateTime, SecondsFormat, Utc};
use waypoint_api::{ActorKind, ActorRef};

mod error;
pub mod rpc;
pub mod rules;
mod seed;
mod service;
pub mod store;

pub use error::{Error, Issues, Result};
pub use service::config::{LIMITS, Loaded};
pub use store::{Store, Tx};

/// Who performs an operation. Every write is attributed to it in the activity log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorCtx {
    pub actor_id: String,
    pub kind: ActorKind,
    /// Whether this caller administers the workspace: the one person of a desktop, an administrator of
    /// a server. An agent never does, whatever token it carries.
    pub is_admin: bool,
}

impl ActorCtx {
    pub fn is_human(&self) -> bool {
        self.kind == ActorKind::Human
    }
}

pub type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

/// One workspace: a store plus the clock the rules read. Cheap to clone.
#[derive(Clone)]
pub struct Workspace {
    store: Arc<dyn Store>,
    clock: Clock,
}

impl Workspace {
    pub fn new(store: Arc<dyn Store>) -> Self {
        Workspace {
            store,
            clock: Arc::new(Utc::now),
        }
    }

    /// A workspace whose time is fixed by the caller, for tests of the time-based rules.
    pub fn with_clock(store: Arc<dyn Store>, clock: Clock) -> Self {
        Workspace { store, clock }
    }

    pub fn store(&self) -> &Arc<dyn Store> {
        &self.store
    }

    pub(crate) fn now_time(&self) -> DateTime<Utc> {
        (self.clock)()
    }

    pub(crate) fn now(&self) -> String {
        self.now_time().to_rfc3339_opts(SecondsFormat::Millis, true)
    }

    pub(crate) fn read<R>(&self, work: impl FnOnce(&dyn Tx) -> Result<R>) -> Result<R> {
        let mut work = Some(work);
        let mut out = None;
        self.store.read(&mut |tx| {
            if let Some(work) = work.take() {
                out = Some(work(tx)?);
            }
            Ok(())
        })?;
        out.ok_or_else(|| Error::Storage("the transaction did not run".into()))
    }

    pub(crate) fn write<R>(&self, work: impl FnOnce(&mut dyn Tx) -> Result<R>) -> Result<R> {
        let mut work = Some(work);
        let mut out = None;
        self.store.write(&mut |tx| {
            if let Some(work) = work.take() {
                out = Some(work(tx)?);
            }
            Ok(())
        })?;
        out.ok_or_else(|| Error::Storage("the transaction did not run".into()))
    }

    /// The `PRAGMA data_version` of the store, which moves when another process commits.
    pub fn data_version(&self) -> Result<i64> {
        self.store.data_version()
    }
}

pub(crate) fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

pub(crate) fn actor_ref(actors: &[waypoint_api::Actor], id: &str) -> ActorRef {
    actors
        .iter()
        .find(|actor| actor.id == id)
        .map(ActorRef::from)
        .unwrap_or_else(|| ActorRef {
            id: id.to_owned(),
            kind: ActorKind::Agent,
            handle: "unknown".into(),
            display_name: "unknown".into(),
        })
}
