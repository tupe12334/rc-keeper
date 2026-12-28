//! Takes a folder away from a foreign `claude remote-control` (CONTRACT.md v4). Scans with
//! `foreign`, then stops the victims with `procs::terminate`.
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::foreign::{self, ProcInfo, ScanError, Victim};
use crate::procs;

/// How long a foreign process gets to exit after SIGTERM before SIGKILL.
pub const GRACE: Duration = Duration::from_secs(5);
/// Most takeovers one supervisor makes inside `WINDOW`. Past that, the folder keeps coming back.
pub const MAX_TAKEOVERS: usize = 3;
pub const WINDOW: Duration = Duration::from_secs(10 * 60);

/// The result of a preview or a takeover.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Takeover {
    /// Pids that were stopped, or that a takeover would stop.
    pub stopped: Vec<u32>,
    /// The supervisor that may start the stopped process again, if one was found.
    pub respawn_risk: Option<String>,
}

/// Counts takeovers inside a sliding window, so a respawned rc cannot be killed forever.
#[derive(Debug, Default)]
pub struct Budget {
    taken: VecDeque<Instant>,
}

impl Budget {
    /// Records a takeover at `now` and returns true. Returns false when the window is full.
    pub fn allow(&mut self, now: Instant) -> bool {
        while self
            .taken
            .front()
            .is_some_and(|&t| now.saturating_duration_since(t) > WINDOW)
        {
            self.taken.pop_front();
        }
        if self.taken.len() >= MAX_TAKEOVERS {
            return false;
        }
        self.taken.push_back(now);
        true
    }

    /// Gives back the last takeover that `allow` recorded, because it could not run.
    pub fn refund(&mut self) {
        self.taken.pop_back();
    }
}

/// Lists what `take_over` would stop. Stops nothing.
pub fn preview(folder: &Path, config_dir: Option<&Path>) -> Result<Takeover, ScanError> {
    Ok(scan(foreign::snapshot(), folder, config_dir)?.0)
}

/// Stops the foreign rc processes in `folder` that use `config_dir`, and their session children.
/// Each pid is re-verified against a fresh process table right before any signal.
pub fn take_over(folder: &Path, config_dir: Option<&Path>) -> Result<Takeover, ScanError> {
    let (taken, victims) = scan(foreign::snapshot(), folder, config_dir)?;
    procs::terminate(&victims, GRACE, |victim| {
        still_same(foreign::snapshot(), victim)
    });
    Ok(taken)
}

/// A failed re-check counts as "not the same process": a pid that is not verified gets no signal.
fn still_same(table: Result<Vec<ProcInfo>, ScanError>, victim: &Victim) -> bool {
    match table {
        Ok(table) => foreign::same_process(&table, victim),
        Err(e) => {
            eprintln!("rc-core: pid {} was not signalled: {e}", victim.pid);
            false
        }
    }
}

/// The one place where a failed process scan reaches `preview` and `take_over`.
fn scan(
    table: Result<Vec<ProcInfo>, ScanError>,
    folder: &Path,
    config_dir: Option<&Path>,
) -> Result<(Takeover, Vec<Victim>), ScanError> {
    let table = table?;
    let inherited = std::env::var_os("CLAUDE_CONFIG_DIR");
    let account = instance_account(config_dir, inherited.as_deref());
    let plan = foreign::plan(&table, folder, account.as_deref(), std::process::id());
    let taken = Takeover {
        stopped: plan.victims.iter().map(|v| v.pid).collect(),
        respawn_risk: plan.respawn_risk,
    };
    Ok((taken, plan.victims))
}

/// The Claude account a takeover serves: the instance's `config_dir`, else the daemon's
/// inherited `CLAUDE_CONFIG_DIR` when it is set and not empty. None is `~/.claude`.
fn instance_account(config_dir: Option<&Path>, inherited: Option<&OsStr>) -> Option<PathBuf> {
    config_dir
        .map(Path::to_path_buf)
        .or_else(|| inherited.filter(|v| !v.is_empty()).map(PathBuf::from))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_account_prefers_the_instance_then_the_inherited_dir() {
        let inherited = OsStr::new("/inherited");
        let explicit = Path::new("/explicit");
        assert_eq!(
            instance_account(Some(explicit), Some(inherited)),
            Some(PathBuf::from("/explicit"))
        );
        assert_eq!(
            instance_account(None, Some(inherited)),
            Some(PathBuf::from("/inherited"))
        );
        assert_eq!(instance_account(None, Some(OsStr::new(""))), None);
        assert_eq!(instance_account(None, None), None);
    }

    #[test]
    fn a_failed_scan_is_an_error_and_not_an_empty_takeover() {
        let failed = || Err(ScanError("denied".into()));
        let error = scan(failed(), Path::new("/repo"), None).unwrap_err();
        assert_eq!(error.to_string(), "cannot read the process table: denied");
        // A table that was read and holds no foreign rc stays a success.
        let (taken, victims) = scan(Ok(Vec::new()), Path::new("/repo"), None).unwrap();
        assert_eq!((taken, victims), (Takeover::default(), Vec::new()));
    }

    #[test]
    fn a_refunded_takeover_does_not_count() {
        let mut budget = Budget::default();
        let now = Instant::now();
        for _ in 0..=MAX_TAKEOVERS {
            assert!(budget.allow(now));
            budget.refund();
        }
    }

    #[test]
    fn respawn_loop_stops_after_the_limit() {
        let mut budget = Budget::default();
        let t0 = Instant::now();
        assert!(budget.allow(t0));
        assert!(budget.allow(t0 + Duration::from_secs(1)));
        assert!(budget.allow(t0 + Duration::from_secs(2)));
        // The fourth takeover inside the window is refused.
        assert!(!budget.allow(t0 + Duration::from_secs(3)));
        // Once the oldest falls out of the window, a takeover is allowed again.
        assert!(budget.allow(t0 + WINDOW + Duration::from_secs(1)));
    }
}
