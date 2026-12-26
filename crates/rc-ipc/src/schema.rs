//! Wire types for the docs and for dispatch.
//!
//! The `rc-core` data types have no `JsonSchema` derive, and `rc-core` is owned elsewhere.
//! Each shadow below mirrors one real type. `check_*` fns destructure the real type
//! with no `..`, so a new or renamed field breaks the build here.
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One folder that runs `claude remote-control`.
#[derive(Default, JsonSchema)]
#[schemars(remote = "rc_core::InstanceConfig")]
#[serde(rename_all = "camelCase", default)]
pub struct InstanceConfig {
    /// Stable id. Empty on `add_instance`: the daemon generates one.
    pub id: String,
    /// Folder that `claude remote-control` runs in.
    pub folder: PathBuf,
    pub name: Option<String>,
    pub chrome: bool,
    /// Claude config dir for this rc, passed as `CLAUDE_CONFIG_DIR`. It picks the Claude account,
    /// so two instances can serve one folder with two accounts. `null` means claude's default.
    pub claude_config_dir: Option<PathBuf>,
    /// One of `acceptEdits`, `auto`, `bypassPermissions`, `default`, `dontAsk`, `plan`.
    pub permission_mode: Option<String>,
    /// One of `same-dir`, `worktree`, `session`.
    pub spawn: Option<String>,
    pub capacity: Option<u32>,
    pub create_session_in_dir: Option<bool>,
    pub session_name_prefix: Option<String>,
    /// Extra arguments for `claude remote-control`.
    pub extra_args: Vec<String>,
    pub auto_trust: bool,
    pub auto_start: bool,
    /// Stop the other claude rc in the folder when this instance is folder-busy, then retry.
    pub force_boot: bool,
}

/// Daemon settings. Shared by all instances.
#[derive(Default, JsonSchema)]
#[schemars(remote = "rc_core::Settings")]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Path to the `claude` binary. `null` means detect it.
    pub claude_bin: Option<PathBuf>,
    /// Keep the computer from sleeping while the daemon runs.
    pub keep_awake: bool,
}

#[derive(Default, JsonSchema)]
#[schemars(remote = "rc_core::State")]
#[serde(rename_all = "kebab-case")]
pub enum State {
    #[default]
    Stopped,
    Starting,
    Running,
    Restarting,
    FolderBusy,
    NeedsTrust,
    Error,
}

#[derive(JsonSchema)]
#[schemars(remote = "rc_core::InstanceStatus")]
#[serde(rename_all = "camelCase")]
pub struct InstanceStatus {
    pub id: String,
    pub state: State,
    pub pid: Option<u32>,
    pub sessions: u32,
    pub uptime_secs: Option<u64>,
    pub restarts: u32,
    pub next_retry_secs: Option<u64>,
    pub last_error: Option<String>,
    pub session_urls: Vec<String>,
}

#[derive(JsonSchema)]
#[schemars(remote = "rc_core::InstanceView")]
#[serde(rename_all = "camelCase")]
pub struct InstanceView {
    pub config: InstanceConfig,
    pub status: InstanceStatus,
}

/// Compile-time checks. Each `check_*` destructures the real `rc_core` type with no `..`,
/// then builds the shadow from those fields. A missing, renamed or retyped field fails the build.
#[allow(dead_code)]
fn check_instance_config(v: rc_core::InstanceConfig) -> InstanceConfig {
    let rc_core::InstanceConfig {
        id,
        folder,
        name,
        chrome,
        claude_config_dir,
        permission_mode,
        spawn,
        capacity,
        create_session_in_dir,
        session_name_prefix,
        extra_args,
        auto_trust,
        auto_start,
        force_boot,
    } = v;
    InstanceConfig {
        id,
        folder,
        name,
        chrome,
        claude_config_dir,
        permission_mode,
        spawn,
        capacity,
        create_session_in_dir,
        session_name_prefix,
        extra_args,
        auto_trust,
        auto_start,
        force_boot,
    }
}

#[allow(dead_code)]
fn check_settings(v: rc_core::Settings) -> Settings {
    let rc_core::Settings {
        claude_bin,
        keep_awake,
    } = v;
    Settings {
        claude_bin,
        keep_awake,
    }
}

#[allow(dead_code)]
fn check_state(v: rc_core::State) -> State {
    match v {
        rc_core::State::Stopped => State::Stopped,
        rc_core::State::Starting => State::Starting,
        rc_core::State::Running => State::Running,
        rc_core::State::Restarting => State::Restarting,
        rc_core::State::FolderBusy => State::FolderBusy,
        rc_core::State::NeedsTrust => State::NeedsTrust,
        rc_core::State::Error => State::Error,
    }
}

#[allow(dead_code)]
fn check_instance_status(v: rc_core::InstanceStatus) -> InstanceStatus {
    let rc_core::InstanceStatus {
        id,
        state,
        pid,
        sessions,
        uptime_secs,
        restarts,
        next_retry_secs,
        last_error,
        session_urls,
    } = v;
    InstanceStatus {
        id,
        state: check_state(state),
        pid,
        sessions,
        uptime_secs,
        restarts,
        next_retry_secs,
        last_error,
        session_urls,
    }
}

#[allow(dead_code)]
fn check_instance_view(v: rc_core::InstanceView) -> InstanceView {
    let rc_core::InstanceView { config, status } = v;
    InstanceView {
        config: check_instance_config(config),
        status: check_instance_status(status),
    }
}

/// Result of `force_start` and `preview_force_start`. `stopped` lists the pids that were stopped
/// (or, for a preview, that would be stopped).
#[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TakeoverResult {
    pub stopped: Vec<u32>,
    /// What may start a stopped process again, e.g. `launchd (ppid 1)`. Null when nothing was found.
    pub respawn_risk: Option<String>,
}

impl From<rc_core::Takeover> for TakeoverResult {
    fn from(t: rc_core::Takeover) -> Self {
        TakeoverResult {
            stopped: t.stopped,
            respawn_risk: t.respawn_risk,
        }
    }
}

/// Params of `get_logs`, `remove_instance`, `start_instance`, `stop_instance`, `restart_instance`,
/// `force_start` and `preview_force_start`.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct IdParams {
    pub id: String,
}

/// Params of `add_instance` and `update_instance`.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct CfgParams {
    #[schemars(with = "InstanceConfig")]
    pub cfg: rc_core::InstanceConfig,
}

/// Params of `set_settings`. Absent or `null` `claudeBin` clears the claude binary path.
/// Absent or `null` `keepAwake` keeps the current value.
#[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct SetSettingsParams {
    pub claude_bin: Option<PathBuf>,
    pub keep_awake: Option<bool>,
}

/// Result of `ping`. `configDir` is the canonical config dir the daemon serves.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PingResult {
    pub version: String,
    pub pid: u32,
    pub config_dir: String,
}

/// Result of `get_settings`. `autostart` is always `null`: the GUI owns login autostart.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GetSettingsResult {
    pub claude_bin: Option<PathBuf>,
    pub keep_awake: bool,
    /// True while the daemon holds the OS sleep block. False when `keepAwake` is on but the OS refused.
    pub keeping_awake: bool,
    pub autostart: (),
}
