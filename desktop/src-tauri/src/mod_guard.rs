//! Crash-loop tracking for launch-time Safe Mode.
//!
//! The guard is a tiny JSON file in the launcher folder. A Play launch marks it
//! running; a clean exit clears the failure streak, a failed exit or a stale
//! running marker increments it. Safe Mode is only ever applied when the user
//! asks for it, or after two failed launches while mod conveniences are enabled.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::settings;

const GUARD_FILE: &str = "mod-launch-state.json";

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LaunchGuard {
    pub running: bool,
    pub safe_mode: bool,
    pub auto_safe: bool,
    pub consecutive_failures: u32,
    pub last_exit_ok: Option<bool>,
    pub last_exit_code: Option<i32>,
    pub last_started: Option<u64>,
    pub last_finished: Option<u64>,
}

impl LaunchGuard {
    pub fn safe_mode_recommended(&self) -> bool {
        self.consecutive_failures > 0 && self.last_exit_ok == Some(false)
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SafeModeReport {
    pub active: bool,
    pub auto: bool,
    pub native_mods: usize,
    pub vise_plugins: usize,
    pub vise_scripts: usize,
}

fn path(base: &Path) -> PathBuf {
    base.join(GUARD_FILE)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn load(base: &Path) -> LaunchGuard {
    fs::read(path(base))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save(base: &Path, guard: &LaunchGuard) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(guard)?;
    bytes.push(b'\n');
    settings::atomic_write(&path(base), &bytes)
}

/// On launcher startup, a `running` marker means the previous session was
/// force-closed, lost power, or crashed before the guard could record its exit.
pub fn recover(base: &Path) -> LaunchGuard {
    let mut guard = load(base);
    if guard.running {
        guard.running = false;
        guard.consecutive_failures = guard.consecutive_failures.saturating_add(1);
        guard.last_exit_ok = Some(false);
        guard.last_exit_code = None;
        guard.last_finished = Some(now());
        let _ = save(base, &guard);
    }
    guard
}

/// Whether the next normal Play should automatically use Safe Mode. If the last
/// launch was already Safe Mode and still failed, the mods are probably not the
/// cause, so the next launch is left normal.
pub fn should_auto_safe(guard: &LaunchGuard, conveniences: bool) -> bool {
    conveniences
        && guard.consecutive_failures >= 2
        && !(guard.safe_mode && guard.last_exit_ok == Some(false))
}

pub fn begin(base: &Path, safe_mode: bool, auto_safe: bool) -> LaunchGuard {
    let mut guard = load(base);
    if guard.running {
        guard.consecutive_failures = guard.consecutive_failures.saturating_add(1);
        guard.last_exit_ok = Some(false);
    }
    guard.running = true;
    guard.safe_mode = safe_mode;
    guard.auto_safe = auto_safe;
    guard.last_started = Some(now());
    let _ = save(base, &guard);
    guard
}

pub fn complete(base: &Path, success: bool, cancelled: bool, code: Option<i32>, safe_mode: bool) {
    let mut guard = load(base);
    guard.running = false;
    guard.safe_mode = safe_mode;
    guard.last_exit_ok = Some(success || cancelled);
    guard.last_exit_code = code;
    guard.last_finished = Some(now());
    if cancelled {
        // The user stopped the process; neither a crash nor a clean game exit.
    } else if success {
        guard.consecutive_failures = 0;
    } else {
        guard.consecutive_failures = guard.consecutive_failures.saturating_add(1);
    }
    let _ = save(base, &guard);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_marker_and_failed_exits_build_a_streak_and_clear_on_success() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        assert!(recover(base).consecutive_failures == 0);

        begin(base, false, false);
        let after_crash = recover(base);
        assert_eq!(after_crash.consecutive_failures, 1);
        assert!(after_crash.safe_mode_recommended());
        assert!(!should_auto_safe(&after_crash, false));
        assert!(!should_auto_safe(&after_crash, true));

        begin(base, false, false);
        complete(base, false, false, Some(1), false);
        let streak = load(base);
        assert_eq!(streak.consecutive_failures, 2);
        assert!(!streak.running);
        assert!(should_auto_safe(&streak, true));

        begin(base, true, true);
        complete(base, false, true, None, true);
        assert_eq!(load(base).consecutive_failures, 2);

        begin(base, false, false);
        complete(base, true, false, Some(0), false);
        let clean = load(base);
        assert_eq!(clean.consecutive_failures, 0);
        assert!(!clean.safe_mode_recommended());
        assert!(!should_auto_safe(&clean, true));
    }

    #[test]
    fn a_failed_safe_mode_launch_does_not_force_safe_mode_again() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        begin(base, false, false);
        complete(base, false, false, Some(1), false);
        begin(base, false, false);
        complete(base, false, false, Some(1), false);
        assert!(should_auto_safe(&load(base), true));
        begin(base, true, true);
        complete(base, false, false, Some(1), true);
        assert!(!should_auto_safe(&load(base), true));
    }
}
