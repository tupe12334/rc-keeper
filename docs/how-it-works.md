# How it works

rc-keeper starts each `claude remote-control` server in a pseudo-terminal and watches it. If the server exits, the daemon starts it again, with a growing delay between tries.

The daemon owns all folders. The desktop app and the `rc-keeper` command are clients of the daemon. Closing the desktop app does not stop the daemon.

## Rules

- Only one server runs per folder. Stop any terminal `claude rc` in that folder first.
- When Claude asks you to trust the folder, rc-keeper can answer for you. Turn on auto-trust for that folder only.

## Several Claude accounts

Each instance can use its own Claude account. Set a config dir per account, so one machine serves folders for several accounts.

1. Log in once per config dir:

   ```sh
   CLAUDE_CONFIG_DIR=~/.claude-work claude auth login
   ```

2. Run `claude remote-control` once with the same config dir, to answer the one-time `Enable Remote Control? (y/n)` prompt:

   ```sh
   CLAUDE_CONFIG_DIR=~/.claude-work claude remote-control
   ```

3. Add the instance with the config dir:

   ```sh
   rc-keeper add ~ --claude-config-dir ~/.claude-work --name work
   ```

Two instances can serve the same folder when they use different config dirs. A takeover stops only the `claude remote-control` that uses the same config dir.

## Related

- [CLI reference](reference/cli.md)
- [IPC reference](reference/ipc.md)
