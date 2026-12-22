//! Data types shared by the manager, the UI and the CLI. Serialized as camelCase JSON.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InstanceConfig {
    pub id: String,
    pub name: Option<String>,
    pub folder: PathBuf,
    pub auto_start: bool,
    pub auto_trust: bool,
    pub capacity: Option<u32>,
    pub chrome: bool,
    /// Claude config dir for this rc, passed as `CLAUDE_CONFIG_DIR`. Picks the account. `None` = claude's default.
    pub claude_config_dir: Option<PathBuf>,
    pub create_session_in_dir: Option<bool>,
    pub extra_args: Vec<String>,
    /// On folder-busy, stop the other `claude remote-control` in the folder and retry.
    pub force_boot: bool,
    pub permission_mode: Option<String>,
    pub session_name_prefix: Option<String>,
    pub spawn: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claude_bin: Option<PathBuf>,
    /// Keep the computer from sleeping while the daemon runs. Written only when true.
    #[serde(skip_serializing_if = "is_false")]
    pub keep_awake: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub settings: Settings,
    pub instances: Vec<InstanceConfig>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceView {
    pub config: InstanceConfig,
    pub status: InstanceStatus,
}
