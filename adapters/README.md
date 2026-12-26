# Optional Sidestep adapters

Sidestep runs on its own. Its built-in **Agents** connections use native Windows signals and need no HTTP listener or Node.js. Use the examples below for an HTTP integration. Pick one method per client to avoid duplicate events.

Enable **Agents → Local API** first. Its default is `POST http://127.0.0.1:47321/state` with `Content-Type: application/json`. Click the port number to change `LocalApiPort` and set `SIDESTEP_PORT` to the same number in the sending process. The scripts only address IPv4 loopback.

## Quick check from PowerShell

This sends a two-second status and prints the HTTP reply. Keep details suitable for display on the desktop.

```powershell
'{"source":"build","state":"working","detail":"Running tests","ttl_seconds":2}' |
  curl.exe -q --silent --show-error --noproxy '*' --max-time 1 --header 'Content-Type: application/json' --data-binary '@-' http://127.0.0.1:47321/state
```

Use any of `idle`, `flee`, `thinking`, `working`, `needs_approval`, `interrupted`, `error` or `done`. Optional `ttl_seconds` is a number over 0 through 3600. Omit it for the state default. Use `session` to separate jobs from one source. An `idle` event clears its matching source and session.

## Shell and command hooks

From the project root, use `node adapters/notify.cjs build working 10` on Windows or Unix, or `sh adapters/notify.sh build done` in a POSIX shell with curl. The Node script takes a source, state and optional lifetime in seconds. The shell script takes only the first two. Both ignore stdin, send silently, and give up after 250 ms of network time. A successful exit does not confirm display.

The Node examples use the standard library only and require Node.js 18 or newer. No installation script edits your client settings.

1. Replace `C:/Sidestep/adapters/` in the chosen template with a stable absolute path. Keep the quotes around the script path. Use a path without shell expansion characters and make sure your client can run `node`.
2. Merge the desired event entries into the existing `hooks` object, preserving other settings. [Codex CLI](codex/hooks.json) targets `$CODEX_HOME/hooks.json` (default `~/.codex/hooks.json`). [Claude Code](claude/settings.json) targets `$CLAUDE_CONFIG_DIR/settings.json` (default `~/.claude/settings.json`).
3. Review the commands in the client, approve them if prompted, and reload the client. Remove only those entries to disconnect.

Both command templates request asynchronous execution. Check that your client version supports the listed events and omit unsupported entries. The samples map prompt submission to working, permission requests to needs approval, interruption to interrupted, and completion to done. Claude's stop failure maps to error. The commands send fixed codes and never forward hook input.

## MCP over stdio

Register the following server in a client that accepts `mcpServers`, adapting the path and configuration layout as needed.

```json
{
  "mcpServers": {
    "sidestep": { "command": "node", "args": ["C:/Sidestep/adapters/mcp.cjs"] }
  }
}
```

Call `sidestep_set_state` explicitly with e.g. `{"state":"thinking","session":"build-1","ttl_seconds":5}`. Optional `source` defaults to `mcp`. Stick to 1–40 lowercase letters, digits, dots, underscores or hyphens for source and session, starting with a letter or digit. `preview` is reserved. Optional `detail` is limited to 160 characters. The tool queues up to 16 events and responds immediately. It does not monitor client activity.

## Verification

Run `node --test adapters/tests.cjs` from the project root. These checks use temporary loopback ports and synthetic input. They never launch a client or access its settings. The shell test needs curl and `/bin/sh` or Git for Windows.
