//! Finds the foreign `claude remote-control` processes that serve one folder (CONTRACT.md v4).
//! Pure matching over a process table, so every rule is unit-tested with fake tables.
use std::collections::{HashMap, hash_map::DefaultHasher};
use std::ffi::OsString;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::config;

/// Argument that marks a remote-control session child.
const SESSION_FLAG: &str = "--sdk-url";
const INIT_PID: u32 = 1;
/// JavaScript runtimes. They count only when they run the npm package's entry script.
const JS_RUNTIMES: [&str; 4] = ["node", "bun", "node.exe", "bun.exe"];
const NPM_ENTRY: &str = "@anthropic-ai/claude-code/cli.js";

/// One process as the matcher sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    pub parent: Option<u32>,
    /// Start time from the OS. Tells a reused pid from the process that was matched.
    pub start: u64,
    pub cmd: Vec<String>,
    pub cwd: Option<PathBuf>,
    /// The process's `CLAUDE_CONFIG_DIR`, which picks its Claude account. `None` = claude's default.
    pub config_dir: Option<PathBuf>,
    /// False when the environ could not be read. Such a process is never matched.
    pub env_readable: bool,
}

/// A process to stop. It carries the identity seen at scan time. A kill is refused when the pid
/// now names a process with another start time or another command line or cwd.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Victim {
    pub pid: u32,
    start: u64,
    fingerprint: u64,
}

impl Victim {
    fn of(p: &ProcInfo) -> Victim {
        Victim {
            pid: p.pid,
            start: p.start,
            fingerprint: fingerprint(p),
        }
    }
}

fn fingerprint(p: &ProcInfo) -> u64 {
    let mut hasher = DefaultHasher::new();
    p.cmd.hash(&mut hasher);
    p.cwd.hash(&mut hasher);
    hasher.finish()
}

/// True when a victim (`process`) and the instance we would start share a Claude account.
/// None on either side is `~/.claude`. The caller resolves an instance's inherited dir first.
fn same_account(process: Option<&Path>, instance: Option<&Path>) -> bool {
    same_account_in(process, instance, None, config::home_dir())
}

fn same_account_in(
    process: Option<&Path>,
    instance: Option<&Path>,
    inherited: Option<PathBuf>,
    home: Option<PathBuf>,
) -> bool {
    match (
        account_dir(process, None, home.clone()),
        account_dir(instance, inherited, home),
    ) {
        (None, None) => true,
        (Some(a), Some(b)) => same_dir(&a, &b),
        _ => false,
    }
}

fn account_dir(
    dir: Option<&Path>,
    inherited: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    dir.map(Path::to_path_buf)
        .or(inherited)
        .or_else(|| home.map(|h| h.join(".claude")))
}

/// True when `table` still holds the process that `victim` was taken from.
pub fn same_process(table: &[ProcInfo], victim: &Victim) -> bool {
    table.iter().any(|p| {
        p.pid == victim.pid && p.start == victim.start && fingerprint(p) == victim.fingerprint
    })
}

/// What a takeover would stop, and the supervisor that may start it again.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Foreign rc processes, each followed by its direct `--sdk-url` children.
    pub victims: Vec<Victim>,
    pub respawn_risk: Option<String>,
}

/// The process table could not be read, so nobody knows whether a foreign rc holds the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanError(pub(crate) String);

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read the process table: {}", self.0)
    }
}

impl std::error::Error for ScanError {}

/// Reads the whole process table, with command lines, working dirs and start times.
pub fn snapshot() -> Result<Vec<ProcInfo>, ScanError> {
    let mut sys = System::new().map_err(|e| ScanError(e.to_string()))?;
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::Always)
            .with_cwd(UpdateKind::Always)
            .with_environ(UpdateKind::Always),
    );
    let table = sys
        .processes()
        .iter()
        .map(|(pid, p)| ProcInfo {
            pid: pid.as_u32(),
            parent: p.parent().map(|parent| parent.as_u32()),
            start: p.start_time(),
            cmd: p
                .cmd()
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
            cwd: p.cwd().map(Path::to_path_buf),
            config_dir: config_dir_from_environ(p.environ()),
            env_readable: !p.environ().is_empty(),
        })
        .collect();
    Ok(table)
}

/// The `CLAUDE_CONFIG_DIR` value in a process environ, or None when it is unset or empty.
fn config_dir_from_environ(env: &[OsString]) -> Option<PathBuf> {
    env.iter().find_map(|kv| {
        let kv = kv.to_str()?;
        kv.strip_prefix("CLAUDE_CONFIG_DIR=")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    })
}

/// Plans a takeover of `folder` for the daemon `daemon`. Stops nothing. Only rc processes with
/// the same `config_dir` (Claude account) count: another account's rc does not hold the folder.
/// A `config_dir` of None is `~/.claude`; the caller resolves the daemon's inherited value.
pub fn plan(table: &[ProcInfo], folder: &Path, config_dir: Option<&Path>, daemon: u32) -> Plan {
    let by_pid = index(table);
    let roots = foreign_pids(table, folder, config_dir, daemon);
    if roots.is_empty() {
        return Plan::default();
    }
    let mut victims: Vec<Victim> = Vec::new();
    for root in &roots {
        let session = session_children(table, *root, config_dir);
        for pid in std::iter::once(*root).chain(session) {
            // Never stop anything in the daemon's tree, or an ancestor of the daemon.
            let Some(process) = by_pid.get(&pid) else {
                continue;
            };
            if outside_daemon(&by_pid, pid, daemon) && !victims.iter().any(|v| v.pid == pid) {
                victims.push(Victim::of(process));
            }
        }
    }
    let mut risks: Vec<String> = Vec::new();
    for &pid in &roots {
        if let Some(risk) = respawn_risk(&by_pid, pid).filter(|risk| !risks.contains(risk)) {
            risks.push(risk);
        }
    }
    Plan {
        victims,
        respawn_risk: (!risks.is_empty()).then(|| risks.join(", ")),
    }
}

/// Pids that run `claude remote-control` (or `rc`) in `folder` with `config_dir`, outside the
/// daemon's tree. A `config_dir` of None is `~/.claude`. A process whose cwd cannot be read is
/// never matched.
pub fn foreign_pids(
    table: &[ProcInfo],
    folder: &Path,
    config_dir: Option<&Path>,
    daemon: u32,
) -> Vec<u32> {
    let by_pid = index(table);
    table
        .iter()
        .filter(|p| p.cwd.as_deref().is_some_and(|cwd| same_dir(cwd, folder)))
        .filter(|p| p.env_readable)
        .filter(|p| same_account(p.config_dir.as_deref(), config_dir))
        .filter(|p| is_remote_control(&p.cmd))
        .filter(|p| outside_daemon(&by_pid, p.pid, daemon))
        .map(|p| p.pid)
        .collect()
}

/// True when both paths name one directory. Symlinks resolve through `canonicalize` on both
/// sides. Unix compares device and inode, so two case-only twins on a case-sensitive volume
/// stay apart. Windows folds case, where folder names ignore it.
pub fn same_dir(a: &Path, b: &Path) -> bool {
    let (a, b) = (canonical(a), canonical(b));
    a == b || same_dir_entry(&a, &b)
}

#[cfg(unix)]
fn same_dir_entry(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_dir_entry(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// True when the command line runs `claude remote-control` or `claude rc`.
pub fn is_remote_control(cmd: &[String]) -> bool {
    let Some(at) = claude_index(cmd) else {
        return false;
    };
    cmd.get(at + 1)
        .is_some_and(|sub| sub == "remote-control" || sub == "rc")
}

/// Index of the argument that is the claude program, or None. The program is a binary named
/// `claude` (or `claude.exe`), a native build under a `claude/versions/` dir, or a JavaScript
/// runtime that runs the npm package's `cli.js`.
fn claude_index(cmd: &[String]) -> Option<usize> {
    let first = cmd.first()?;
    if is_claude_program(first) {
        return Some(0);
    }
    let js = JS_RUNTIMES.contains(&base(first));
    (js && cmd
        .get(1)
        .is_some_and(|script| norm(script).ends_with(NPM_ENTRY)))
    .then_some(1)
}

fn is_claude_program(arg: &str) -> bool {
    matches!(base(arg), "claude" | "claude.exe" | "claude.cmd")
        || norm(arg).contains("/claude/versions/")
}

fn base(arg: &str) -> &str {
    arg.rsplit(['/', '\\']).next().unwrap_or(arg)
}

fn norm(arg: &str) -> String {
    arg.replace('\\', "/")
}

/// The direct children of `root` that are claude session processes (`--sdk-url`) of the same
/// account. A child with an unreadable environ is not matched, as its root would not be.
fn session_children(table: &[ProcInfo], root: u32, config_dir: Option<&Path>) -> Vec<u32> {
    table
        .iter()
        .filter(|p| p.parent == Some(root))
        .filter(|p| p.env_readable && same_account(p.config_dir.as_deref(), config_dir))
        .filter(|p| claude_index(&p.cmd).is_some())
        .filter(|p| {
            p.cmd
                .iter()
                .any(|arg| arg == SESSION_FLAG || arg.starts_with("--sdk-url="))
        })
        .map(|p| p.pid)
        .collect()
}

/// True when `pid` is outside the daemon's tree: not the daemon, not below it, not above it.
fn outside_daemon(by_pid: &HashMap<u32, &ProcInfo>, pid: u32, daemon: u32) -> bool {
    pid != daemon && !is_under(by_pid, pid, daemon) && !is_under(by_pid, daemon, pid)
}

fn index(table: &[ProcInfo]) -> HashMap<u32, &ProcInfo> {
    table.iter().map(|p| (p.pid, p)).collect()
}

/// True when `pid` sits below `root` in the parent chain. Guards against parent loops.
fn is_under(by_pid: &HashMap<u32, &ProcInfo>, pid: u32, root: u32) -> bool {
    let mut current = pid;
    for _ in 0..=by_pid.len() {
        let Some(process) = by_pid.get(&current) else {
            return false;
        };
        match process.parent {
            Some(parent) if parent == root => return true,
            Some(parent) if parent != current => current = parent,
            _ => return false,
        }
    }
    false
}

/// Names the supervisor that would start `pid` again, or None when nothing restarts it.
fn respawn_risk(by_pid: &HashMap<u32, &ProcInfo>, pid: u32) -> Option<String> {
    let parent = by_pid.get(&pid)?.parent?;
    if parent == INIT_PID {
        let owner = if cfg!(target_os = "macos") {
            "launchd"
        } else {
            "init or systemd"
        };
        return Some(format!("{owner} (ppid 1)"));
    }
    let name = base(by_pid.get(&parent)?.cmd.first()?);
    if name.contains("rc-keeper") {
        return Some(format!("rc-keeper (pid {parent})"));
    }
    if name.contains("systemd") {
        return Some(format!("systemd (pid {parent})"));
    }
    None
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests;
