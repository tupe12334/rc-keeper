use super::*;

fn proc(pid: u32, parent: Option<u32>, cmd: &[&str], cwd: Option<&str>) -> ProcInfo {
    ProcInfo {
        pid,
        parent,
        start: 1,
        cmd: cmd.iter().map(|s| s.to_string()).collect(),
        cwd: cwd.map(PathBuf::from),
        config_dir: None,
        env_readable: true,
    }
}

fn cmd(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| s.to_string()).collect()
}

const DAEMON: u32 = 100;

#[test]
fn another_accounts_rc_does_not_hold_the_folder() {
    let rc = |pid, dir: Option<&str>| ProcInfo {
        config_dir: dir.map(PathBuf::from),
        ..proc(
            pid,
            Some(1),
            &["claude", "remote-control"],
            Some("/work/app"),
        )
    };
    let table = vec![
        rc(200, None),
        rc(201, Some("/home/u/.claude-b")),
        rc(202, Some("/home/u/.claude-c")),
    ];
    let app = Path::new("/work/app");
    assert_eq!(foreign_pids(&table, app, None, DAEMON), vec![200]);
    assert_eq!(
        foreign_pids(&table, app, Some(Path::new("/home/u/.claude-b")), DAEMON),
        vec![201]
    );
}

#[test]
fn matches_claude_binary_native_build_and_npm_entry() {
    assert!(is_remote_control(&cmd(&["claude", "remote-control"])));
    assert!(is_remote_control(&cmd(&["/x/bin/claude", "rc"])));
    assert!(is_remote_control(&cmd(&[
        "C:\\bin\\claude.exe",
        "remote-control"
    ])));
    // Native install: argv[0] is the version binary under claude/versions.
    assert!(is_remote_control(&cmd(&[
        "/Users/u/.local/share/claude/versions/2.1.316",
        "remote-control"
    ])));
    // npm install: node runs the package entry script.
    assert!(is_remote_control(&cmd(&[
        "node",
        "/usr/lib/node_modules/@anthropic-ai/claude-code/cli.js",
        "remote-control"
    ])));
    assert!(is_remote_control(&cmd(&[
        "bun",
        "/x/node_modules/@anthropic-ai/claude-code/cli.js",
        "remote-control"
    ])));
}

#[test]
fn rejects_other_commands() {
    assert!(!is_remote_control(&cmd(&["claude", "--print"])));
    assert!(!is_remote_control(&cmd(&["vim", "remote-control"])));
    assert!(!is_remote_control(&cmd(&["vim", "/x/rc"])));
    // A flag value named `rc` is not the subcommand.
    assert!(!is_remote_control(&cmd(&["claude", "--name", "rc"])));
    assert!(!is_remote_control(&cmd(&["claude"])));
    assert!(!is_remote_control(&[]));
    // Shells and other interpreters are not claude launchers.
    assert!(!is_remote_control(&cmd(&[
        "/bin/sh",
        "/x/claude",
        "remote-control"
    ])));
    assert!(!is_remote_control(&cmd(&[
        "python3",
        "/x/claude",
        "remote-control"
    ])));
    // A node script that is not the npm package.
    assert!(!is_remote_control(&cmd(&[
        "node",
        "/x/app.js",
        "remote-control"
    ])));
}

#[test]
fn finds_only_matching_cwd_outside_daemon_tree() {
    let table = vec![
        proc(DAEMON, Some(1), &["rc-keeper", "daemon"], Some("/x")),
        proc(
            200,
            Some(1),
            &["claude", "remote-control"],
            Some("/work/app"),
        ),
        proc(
            201,
            Some(1),
            &["claude", "remote-control"],
            Some("/work/other"),
        ),
        proc(202, Some(1), &["vim", "remote-control"], Some("/work/app")),
        // Own instance child: a descendant of the daemon.
        proc(
            300,
            Some(DAEMON),
            &["claude", "remote-control"],
            Some("/work/app"),
        ),
    ];
    assert_eq!(
        foreign_pids(&table, Path::new("/work/app"), None, DAEMON),
        vec![200]
    );
}

#[test]
fn process_with_unreadable_cwd_is_never_matched() {
    let table = vec![proc(200, Some(1), &["claude", "remote-control"], None)];
    assert!(foreign_pids(&table, Path::new("/work/app"), None, DAEMON).is_empty());
}

#[test]
fn process_with_unreadable_environ_is_never_matched() {
    // Its account is unknown, so it could belong to another account than the default.
    let mut unreadable = proc(
        200,
        Some(1),
        &["claude", "remote-control"],
        Some("/work/app"),
    );
    unreadable.env_readable = false;
    let table = vec![unreadable];
    assert!(foreign_pids(&table, Path::new("/work/app"), None, DAEMON).is_empty());
}

#[test]
fn descendant_of_daemon_is_never_foreign_even_through_a_middle_process() {
    let table = vec![
        proc(DAEMON, Some(1), &["rc-keeper"], None),
        proc(400, Some(DAEMON), &["sh"], None),
        proc(
            401,
            Some(400),
            &["claude", "remote-control"],
            Some("/work/app"),
        ),
    ];
    assert!(foreign_pids(&table, Path::new("/work/app"), None, DAEMON).is_empty());
}

#[test]
fn daemon_ancestor_is_never_matched() {
    // Pid 50 runs the folder's rc and is the daemon's parent.
    let table = vec![
        proc(
            50,
            Some(1),
            &["claude", "remote-control"],
            Some("/work/app"),
        ),
        proc(DAEMON, Some(50), &["rc-keeper", "daemon"], None),
    ];
    assert!(foreign_pids(&table, Path::new("/work/app"), None, DAEMON).is_empty());
}

#[test]
fn plan_adds_direct_session_children_only() {
    let table = vec![
        proc(DAEMON, Some(1), &["rc-keeper"], None),
        proc(
            200,
            Some(1),
            &["claude", "remote-control"],
            Some("/work/app"),
        ),
        proc(
            210,
            Some(200),
            &["claude", "--sdk-url", "wss://x"],
            Some("/work/app"),
        ),
        // A deeper session child is not a direct child, so it is left alone.
        proc(211, Some(210), &["claude", "--sdk-url=wss://y"], None),
        proc(220, Some(200), &["sleep", "5"], None),
        // grep is not a claude program, even with the flag in its arguments.
        proc(230, Some(200), &["grep", "--sdk-url", "log"], None),
    ];
    let pids: Vec<u32> = plan(&table, Path::new("/work/app"), None, DAEMON)
        .victims
        .iter()
        .map(|v| v.pid)
        .collect();
    assert_eq!(pids, vec![200, 210]);
}

#[test]
fn plan_reports_respawn_risk_for_launchd_and_daemon_parents() {
    let table = vec![
        proc(
            DAEMON,
            Some(1),
            &["/usr/local/bin/rc-keeper", "daemon"],
            None,
        ),
        proc(
            200,
            Some(1),
            &["claude", "remote-control"],
            Some("/work/app"),
        ),
        proc(500, Some(1), &["/usr/local/bin/rc-keeper", "daemon"], None),
        proc(
            501,
            Some(500),
            &["claude", "remote-control"],
            Some("/work/app"),
        ),
    ];
    let risk = plan(&table, Path::new("/work/app"), None, DAEMON)
        .respawn_risk
        .unwrap();
    assert!(risk.contains("(ppid 1)"), "{risk}");
    assert!(risk.contains("rc-keeper (pid 500)"), "{risk}");
}

#[test]
fn plan_has_no_risk_under_a_shell() {
    let table = vec![
        proc(DAEMON, Some(1), &["rc-keeper"], None),
        proc(300, Some(7), &["zsh"], None),
        proc(
            200,
            Some(300),
            &["claude", "remote-control"],
            Some("/work/app"),
        ),
    ];
    let plan = plan(&table, Path::new("/work/app"), None, DAEMON);
    assert_eq!(plan.victims.len(), 1);
    assert_eq!(plan.respawn_risk, None);
}

#[test]
fn reused_pid_with_new_start_time_is_not_the_victim() {
    let before = vec![proc(
        200,
        Some(1),
        &["claude", "remote-control"],
        Some("/work/app"),
    )];
    let victim = plan(&before, Path::new("/work/app"), None, DAEMON)
        .victims
        .remove(0);
    assert!(same_process(&before, &victim));

    let mut reused = before;
    reused[0].start = 2;
    assert!(!same_process(&reused, &victim));
}

#[test]
fn same_pid_with_new_command_or_cwd_is_not_the_victim() {
    let before = vec![proc(
        200,
        Some(1),
        &["claude", "remote-control"],
        Some("/work/app"),
    )];
    let victim = plan(&before, Path::new("/work/app"), None, DAEMON)
        .victims
        .remove(0);

    let mut other_cmd = before.clone();
    other_cmd[0].cmd = cmd(&["claude", "--print"]);
    assert!(!same_process(&other_cmd, &victim));

    let mut other_cwd = before;
    other_cwd[0].cwd = Some(PathBuf::from("/work/other"));
    assert!(!same_process(&other_cwd, &victim));
    assert!(!same_process(&[], &victim));
}

#[test]
fn folder_compare_folds_case_only_where_names_ignore_case() {
    assert_eq!(
        same_dir(
            Path::new("/nonexistent/Work/App"),
            Path::new("/nonexistent/work/app")
        ),
        cfg!(windows)
    );
    assert!(same_dir(
        Path::new("/nonexistent/a"),
        Path::new("/nonexistent/a")
    ));
}

#[test]
fn empty_plan_when_nothing_foreign() {
    let table = vec![proc(DAEMON, Some(1), &["rc-keeper"], None)];
    assert_eq!(
        plan(&table, Path::new("/work/app"), None, DAEMON),
        Plan::default()
    );
}

#[test]
fn config_dir_is_read_from_environ() {
    let env = |vars: &[&str]| vars.iter().map(OsString::from).collect::<Vec<_>>();
    let with = env(&["PATH=/bin", "CLAUDE_CONFIG_DIR=/home/u/.claude-b"]);
    assert_eq!(
        config_dir_from_environ(&with),
        Some(PathBuf::from("/home/u/.claude-b"))
    );
    assert_eq!(config_dir_from_environ(&env(&["PATH=/bin"])), None);
    assert_eq!(config_dir_from_environ(&[]), None);
    // A name that only contains the key is not the key.
    assert_eq!(
        config_dir_from_environ(&env(&["X_CLAUDE_CONFIG_DIR=/x"])),
        None
    );
}

#[test]
fn default_account_follows_inherited_config_dir_and_home() {
    let home = Some(PathBuf::from("/home/u"));
    let inherited = Some(PathBuf::from("/srv/claude-x"));
    // Default instances inherit the daemon's CLAUDE_CONFIG_DIR.
    assert_eq!(
        account_dir(None, inherited.clone(), home.clone()),
        inherited
    );
    assert_eq!(
        account_dir(None, None, home.clone()),
        Some(PathBuf::from("/home/u/.claude"))
    );
    // An explicit ~/.claude is the default account too.
    assert_eq!(
        account_dir(Some(Path::new("/home/u/.claude")), None, home),
        Some(PathBuf::from("/home/u/.claude"))
    );
}

#[test]
fn daemon_inherited_account_is_not_a_victims_account() {
    let home = Some(PathBuf::from("/home/u"));
    let b = Path::new("/srv/claude-b");
    let inherited = Some(PathBuf::from("/srv/claude-b"));
    // A victim with no var runs on ~/.claude, not on the daemon's inherited B.
    assert!(!same_account_in(
        None,
        Some(b),
        inherited.clone(),
        home.clone()
    ));
    // A victim on B matches a default instance, which a spawned child runs on B.
    assert!(same_account_in(Some(b), None, inherited, home.clone()));
    // With nothing inherited, a default instance does not match a victim on B.
    assert!(!same_account_in(Some(b), None, None, home.clone()));
    // Two defaults share ~/.claude.
    assert!(same_account_in(None, None, None, home));
}

#[test]
#[cfg(target_os = "linux")]
fn case_twin_dirs_are_not_the_same_folder() {
    let base = std::env::temp_dir().join(format!("rc-case-{}", std::process::id()));
    let upper = base.join("Acct");
    let lower = base.join("acct");
    std::fs::create_dir_all(&upper).unwrap();
    std::fs::create_dir_all(&lower).unwrap();
    assert!(!same_dir(&upper, &lower));
    assert!(same_dir(&upper, &upper));
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn takeover_skips_session_child_of_another_account() {
    let folder = "/work/app";
    let mut root = proc(10, Some(1), &["claude", "remote-control"], Some(folder));
    root.config_dir = Some(PathBuf::from("/acct/a"));
    let mut child = proc(
        11,
        Some(10),
        &["claude", "--sdk-url", "wss://x"],
        Some(folder),
    );
    child.config_dir = Some(PathBuf::from("/acct/b"));
    let table = vec![proc(DAEMON, Some(1), &["rc-keeper"], None), root, child];
    let plan = plan(
        &table,
        Path::new(folder),
        Some(Path::new("/acct/a")),
        DAEMON,
    );
    assert_eq!(
        plan.victims.iter().map(|v| v.pid).collect::<Vec<_>>(),
        vec![10]
    );
}

#[test]
fn empty_config_dir_env_counts_as_unset() {
    let env = vec![OsString::from("CLAUDE_CONFIG_DIR=")];
    assert_eq!(config_dir_from_environ(&env), None);
}
