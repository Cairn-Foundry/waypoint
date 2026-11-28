// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The backoff on failed sign-ins, so a password cannot be guessed at the speed of the network.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Exponential backoff on failed logins, per client address and per handle.
#[derive(Default)]
pub(crate) struct Limiter {
    failures: Mutex<HashMap<String, (u32, Instant)>>,
}

const FREE_ATTEMPTS: u32 = 5;
const MAX_LOCK_SECS: u64 = 900;

impl Limiter {
    /// Seconds to wait before another attempt, if any key is locked.
    pub(crate) fn locked_for(&self, keys: &[String]) -> Option<u64> {
        let failures = self.failures.lock().ok()?;
        let now = Instant::now();
        keys.iter()
            .filter_map(|key| failures.get(key))
            .filter(|(_, until)| *until > now)
            .map(|(_, until)| (*until - now).as_secs().max(1))
            .max()
    }

    pub(crate) fn fail(&self, keys: &[String]) {
        let Ok(mut failures) = self.failures.lock() else { return };
        let now = Instant::now();
        for key in keys {
            let entry = failures.entry(key.clone()).or_insert((0, now));
            entry.0 += 1;
            if entry.0 >= FREE_ATTEMPTS {
                let secs = 2u64.saturating_pow(entry.0 - FREE_ATTEMPTS).min(MAX_LOCK_SECS);
                entry.1 = now + Duration::from_secs(secs);
            }
        }
        // Old entries go, so a scan of handles cannot grow the map without end.
        if failures.len() > 10_000 {
            failures.retain(|_, (_, until)| *until > now);
        }
    }

    pub(crate) fn succeed(&self, keys: &[String]) {
        if let Ok(mut failures) = self.failures.lock() {
            for key in keys {
                failures.remove(key);
            }
        }
    }
}
