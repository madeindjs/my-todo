//! In-memory login throttling per username: after `MAX_FAILURES` failed
//! attempts the account is locked for `WINDOW`, whatever the password.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

const MAX_FAILURES: u32 = 5;
const WINDOW: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub struct LoginLimiter {
    failures: Mutex<HashMap<String, (u32, Instant)>>,
}

impl LoginLimiter {
    fn key(username: &str) -> String {
        username.trim().to_lowercase()
    }

    pub fn is_locked(&self, username: &str) -> bool {
        let mut map = self.failures.lock().expect("limiter lock");
        match map.get(&Self::key(username)) {
            Some((_, since)) if since.elapsed() >= WINDOW => {
                map.remove(&Self::key(username));
                false
            }
            Some((count, _)) => *count >= MAX_FAILURES,
            None => false,
        }
    }

    pub fn record_failure(&self, username: &str) {
        let mut map = self.failures.lock().expect("limiter lock");
        // Bound memory if someone sprays random usernames.
        if map.len() > 10_000 {
            map.retain(|_, (_, since)| since.elapsed() < WINDOW);
        }
        let entry = map
            .entry(Self::key(username))
            .or_insert((0, Instant::now()));
        if entry.1.elapsed() >= WINDOW {
            *entry = (0, Instant::now());
        }
        entry.0 += 1;
    }

    pub fn reset(&self, username: &str) {
        self.failures
            .lock()
            .expect("limiter lock")
            .remove(&Self::key(username));
    }
}
