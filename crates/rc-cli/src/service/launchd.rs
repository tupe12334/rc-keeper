//! launchd agent (macOS).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use serde::Serialize;

use super::{exe, print_daemon_state, run_cmd, service_dir, write_file};
use rc_ipc::config_dir;

pub const LABEL: &str = "io.github.tupe12334.rckeeper.daemon";

/// launchd agent keys. Field names map to launchd's PascalCase keys.
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Agent {
    label: &'static str,
    program_arguments: Vec<String>,
    environment_variables: BTreeMap<&'static str, String>,
    run_at_load: bool,
    keep_alive: KeepAlive,
    standard_out_path: String,
    standard_error_path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct KeepAlive {
    successful_exit: bool,
}

/// Restarts only after a failed exit. A clean exit from `daemon stop` stays stopped.
pub fn plist_text(exe: &Path, log: &Path, home: &Path) -> String {
    let log = log.display().to_string();
    let path = std::iter::once(format!("{}/.local/bin", home.display()))
        .chain(super::PATH_TAIL.map(String::from))
        .collect::<Vec<_>>()
        .join(":");
    let agent = Agent {
        label: LABEL,
        program_arguments: vec![exe.display().to_string(), "daemon".into()],
        environment_variables: BTreeMap::from([("PATH", path)]),
        run_at_load: true,
        keep_alive: KeepAlive {
            successful_exit: false,
        },
        standard_out_path: log.clone(),
        standard_error_path: log,
    };
    let mut out = Vec::new();
    plist::to_writer_xml(&mut out, &agent).expect("plist serializes to memory");
    String::from_utf8(out).expect("plist XML is UTF-8")
}

fn plist_path() -> Result<PathBuf> {
    let home = dirs::home_dir().context("no home directory")?;
    Ok(service_dir(home.join("Library/LaunchAgents")).join(format!("{LABEL}.plist")))
}

fn uid() -> Result<String> {
    let out = Command::new("id")
        .arg("-u")
        .output()
        .context("cannot run id -u")?;
    if !out.status.success() {
        bail!("id -u failed");
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn install(dry_run: bool) -> Result<()> {
    let path = plist_path()?;
    let home = dirs::home_dir().context("no home directory")?;
    write_file(
        &path,
        &plist_text(&exe()?, &config_dir().join("daemon.log"), &home),
    )?;
    println!("wrote {}", path.display());
    if dry_run {
        println!("dry run: skipped launchctl");
        return Ok(());
    }
    let uid = uid()?;
    // ponytail: bootout fails when not loaded. Ignore, so reinstall works.
    let _ = run_cmd("launchctl", &["bootout", &format!("gui/{uid}/{LABEL}")]);
    run_cmd(
        "launchctl",
        &["bootstrap", &format!("gui/{uid}"), &path.to_string_lossy()],
    )
}

pub fn uninstall(dry_run: bool) -> Result<()> {
    let path = plist_path()?;
    if !dry_run {
        let uid = uid()?;
        // ponytail: bootout fails when not loaded. Ignore.
        let _ = run_cmd("launchctl", &["bootout", &format!("gui/{uid}/{LABEL}")]);
    }
    if path.exists() {
        std::fs::remove_file(&path)?;
        println!("removed {}", path.display());
    } else {
        println!("not installed");
    }
    Ok(())
}

pub fn status() -> Result<()> {
    let path = plist_path()?;
    if path.exists() {
        println!("service: installed ({})", path.display());
    } else {
        println!("service: not installed");
    }
    print_daemon_state();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{plist_text, LABEL};
    use plist::{Dictionary, Value};
    use std::path::Path;

    fn agent() -> Dictionary {
        let text = plist_text(
            Path::new("/Applications/rc & keeper"),
            Path::new("/tmp/daemon.log"),
            Path::new("/Users/me"),
        );
        plist::from_bytes(text.as_bytes()).expect("valid plist")
    }

    fn string(v: Option<&Value>) -> Option<&str> {
        v.and_then(Value::as_string)
    }

    #[test]
    fn plist_runs_daemon_at_load() {
        let a = agent();
        assert_eq!(string(a.get("Label")), Some(LABEL));
        let args: Vec<_> = a["ProgramArguments"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_string)
            .collect();
        assert_eq!(args, ["/Applications/rc & keeper", "daemon"]);
        assert_eq!(a["RunAtLoad"].as_boolean(), Some(true));
        assert_eq!(string(a.get("StandardOutPath")), Some("/tmp/daemon.log"));
        assert_eq!(string(a.get("StandardErrorPath")), Some("/tmp/daemon.log"));
    }

    #[test]
    fn keepalive_restarts_only_on_failure_so_stop_sticks() {
        let keep_alive = agent()["KeepAlive"].as_dictionary().unwrap().clone();
        assert_eq!(keep_alive["SuccessfulExit"].as_boolean(), Some(false));
    }

    #[test]
    fn plist_sets_path_with_absolute_home_bin() {
        let env = agent()["EnvironmentVariables"]
            .as_dictionary()
            .unwrap()
            .clone();
        assert_eq!(
            string(env.get("PATH")),
            Some("/Users/me/.local/bin:/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin")
        );
    }
}
