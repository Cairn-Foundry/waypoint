// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The backoff on failed sign-ins, so a password cannot be guessed at the speed of the network, and
//! the bound on password checks running at once.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

use crate::error::{ApiError, ApiResult, blocking};

/// A password check holds about 19 MiB of argon2 memory, and an unknown handle costs as much as a
/// known one: without a bound, a flood of sign-ins with fresh handles (which no lock ever stops)
/// runs one check per blocking thread and exhausts the memory. Extra checks wait their turn.
pub(crate) struct PasswordGate(Arc<Semaphore>);

impl PasswordGate {
    pub(crate) fn new(permits: usize) -> Self {
        PasswordGate(Arc::new(Semaphore::new(permits.max(1))))
    }

    /// As many checks at once as the machine has cores, eight at most.
    pub(crate) fn for_this_machine() -> Self {
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        Self::new(cores.min(8))
    }

    /// The permit goes with the work, not with the request: a client that hangs up drops the request
    /// future, while the check it started keeps running (and holding its memory) to the end.
    pub(crate) async fn run<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static) -> ApiResult<T> {
        let permit = self.0.clone().acquire_owned().await.map_err(ApiError::internal)?;
        blocking(move || {
            let _permit = permit;
            work()
        })
        .await
    }
}

/// Exponential backoff on failed logins, per client address and per handle. A key is kept as its
/// SHA-256, so a long handle costs the map no more than a short one.
#[derive(Default)]
pub(crate) struct Limiter {
    failures: Mutex<HashMap<[u8; 32], (u32, Instant)>>,
}

const FREE_ATTEMPTS: u32 = 5;
const MAX_LOCK_SECS: u64 = 900;
/// Past this many keys the map is pruned, so a scan of fresh handles never grows it without end.
const MAX_KEYS: usize = 10_000;

fn digest(key: &str) -> [u8; 32] {
    Sha256::digest(key.as_bytes()).into()
}

impl Limiter {
    /// Seconds to wait before another attempt, if any key is locked.
    pub(crate) fn locked_for(&self, keys: &[String]) -> Option<u64> {
        let failures = self.failures.lock().ok()?;
        let now = Instant::now();
        keys.iter()
            .filter_map(|key| failures.get(&digest(key)))
            .filter(|(_, until)| *until > now)
            .map(|(_, until)| (*until - now).as_secs().max(1))
            .max()
    }

    pub(crate) fn fail(&self, keys: &[String]) {
        let Ok(mut failures) = self.failures.lock() else { return };
        let now = Instant::now();
        for key in keys {
            let entry = failures.entry(digest(key)).or_insert((0, now));
            entry.0 += 1;
            if entry.0 >= FREE_ATTEMPTS {
                let secs = 2u64.saturating_pow(entry.0 - FREE_ATTEMPTS).min(MAX_LOCK_SECS);
                entry.1 = now + Duration::from_secs(secs);
            }
        }
        if failures.len() > MAX_KEYS {
            prune(&mut failures, now);
        }
    }

    pub(crate) fn succeed(&self, keys: &[String]) {
        if let Ok(mut failures) = self.failures.lock() {
            for key in keys {
                failures.remove(&digest(key));
            }
        }
    }
}

/// Drops the keys no longer locked, then, if a flood of locked keys still fills the map, those whose
/// lock ends first: the long locks of a handle under a real attack are the last to go. It prunes to
/// three quarters of the bound, so a full map is not scanned again on the very next failure.
fn prune(failures: &mut HashMap<[u8; 32], (u32, Instant)>, now: Instant) {
    failures.retain(|_, (_, until)| *until > now);
    let target = MAX_KEYS * 3 / 4;
    if failures.len() <= target {
        return;
    }
    let mut ends: Vec<Instant> = failures.values().map(|(_, until)| *until).collect();
    let excess = failures.len() - target;
    let (_, cutoff, _) = ends.select_nth_unstable(excess - 1);
    let cutoff = *cutoff;
    failures.retain(|_, (_, until)| *until > cutoff);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_gate_bounds_the_checks_running_at_once() {
        let gate = Arc::new(PasswordGate::new(2));
        let (running, peak) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let checks: Vec<_> = (0..16)
            .map(|_| {
                let (gate, running, peak) = (gate.clone(), running.clone(), peak.clone());
                tokio::spawn(async move {
                    gate.run(move || {
                        let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                        peak.fetch_max(now, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(20));
                        running.fetch_sub(1, Ordering::SeqCst);
                    })
                    .await
                })
            })
            .collect();
        for check in checks {
            assert!(check.await.expect("joined").is_ok());
        }
        assert_eq!(peak.load(Ordering::SeqCst), 2, "never more checks at once than permits");
    }

    /// A client that hangs up mid check: its request future is dropped, its check is not.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_abandoned_check_keeps_its_permit_until_it_ends() {
        let gate = Arc::new(PasswordGate::new(2));
        let (running, peak) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let start = |gate: Arc<PasswordGate>, running: Arc<AtomicUsize>, peak: Arc<AtomicUsize>| {
            tokio::spawn(async move {
                gate.run(move || {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(100));
                    running.fetch_sub(1, Ordering::SeqCst);
                })
                .await
            })
        };
        let abandoned: Vec<_> = (0..8)
            .map(|_| start(gate.clone(), running.clone(), peak.clone()))
            .collect();
        tokio::time::sleep(Duration::from_millis(20)).await;
        for check in &abandoned {
            check.abort();
        }
        let kept: Vec<_> = (0..8)
            .map(|_| start(gate.clone(), running.clone(), peak.clone()))
            .collect();
        for check in kept {
            assert!(check.await.expect("joined").is_ok());
        }
        while running.load(Ordering::SeqCst) > 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            peak.load(Ordering::SeqCst),
            2,
            "a dropped request freed the permit of a running check"
        );
        assert_eq!(gate.0.available_permits(), 2);
    }

    #[test]
    fn a_flood_of_handles_stays_bounded_and_keeps_the_long_locks() {
        let limiter = Limiter::default();
        let target = vec!["handle:sam".to_owned()];
        for _ in 0..15 {
            limiter.fail(&target);
        }
        let locked = limiter.locked_for(&target).expect("locked");
        for n in 0..(2 * MAX_KEYS) {
            let fresh = vec![format!("handle:{n}-{}", "x".repeat(200))];
            for _ in 0..FREE_ATTEMPTS {
                limiter.fail(&fresh);
            }
        }
        assert!(limiter.failures.lock().expect("map").len() <= MAX_KEYS);
        assert!(
            limiter.locked_for(&target).is_some_and(|wait| wait + 1 >= locked),
            "the flood lifted the lock of the attacked handle"
        );
    }
}
