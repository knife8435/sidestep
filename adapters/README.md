# Sidestep adapters for Windows

**Choose one connection per client.** Sidestep’s **Harnesses → Connect** uses native Windows signals for Codex, Claude Code and Antigravity. Those connections work with the local API off. The optional presets below use HTTP for more lifecycle events and short speech bubble messages.

## Set up one HTTP preset

1. Keep this entire `adapters` folder at a stable path, such as `C:\Sidestep\adapters`. Make sure the client can run Node.js 18 or newer. No npm install is needed.
2. In Sidestep enable **Harnesses → Local API**. It starts off. Choose **Activity → Bubbles** and try **Waiting**. The default URL is `http://127.0.0.1:47321/state`. For a different port, set `SIDESTEP_PORT` to the same number in the environment of the client before launching it.
3. Run a preview from the folder containing `adapters`. Replace `codex` with another name from the table to select that preset. The preview prints JSON with the local path filled in, or a command for Aider. It never opens or writes a client profile.

```powershell
node .\adapters\preset.cjs codex
```

| Preview name | Windows setup and payload reference | Coverage |
| --- | --- | --- |
| `codex` | [Codex CLI and local desktop](HOOKS.md#codex-cli-and-desktop) | Prompt, model attempts, tools, approval, interruption, stop |
| `claude` | [Claude Code](HOOKS.md#claude-code) | Prompt, tools, approval, interruption, stop and failures |
| `antigravity` | [Google Antigravity](HOOKS.md#google-antigravity) | Model calls, tools, input requests and termination reasons |
| `gemini` | [Gemini CLI](HOOKS.md#gemini-cli) | Prompt, tools, tool permission and completion |
| `copilot` | [GitHub Copilot CLI](OTHER-HARNESSES.md#github-copilot-cli) | Prompt, tool results, errors and agent stop |
| `aider` | [Aider](OTHER-HARNESSES.md#aider) | Ready for input only |

Back up the target file. Review the preview and **merge** the event arrays at the linked path. Preserve other handlers. Avoid pasting duplicate JSON keys or redirecting the preview over a settings file. If switching from a native connection, disconnect that copy first. Check older Sidestep paths and remove only entries you recognize. Review new commands in the client and start a fresh local session. To undo, remove only the added commands or omit the Aider flags.

## What reaches the pet

`hook.cjs` reads one JSON object from stdin except for Aider. It sends a single HTTP POST with `source`, `state`, a fixed `detail` and `ttl_seconds`. If a session ID is available it sends a short hash in `session` to separate parallel jobs. It does not forward original IDs, prompts, tool arguments, results, paths or error text. It writes no logs and makes no permission decisions.

| Trigger | Example detail | State | TTL in seconds |
| --- | --- | --- | ---: |
| Prompt | Starting a turn | `working` | 300 |
| Tool start | Using a tool | `working` | 120 |
| Model call | Planning the next step | `thinking` | 120 |
| Tool result | Reviewing the result | `thinking` | 90 |
| Background work | Finishing background work | `working` | 90 |
| Approval or input | Waiting for permission | `needs_approval` | 120 |
| Failure | Tool failed | `error` | 7 |
| Interruption or limit | Turn cancelled | `interrupted` | 6 |
| Stop or ready | Turn finished | `done` | 5 |

The presets send an explicit TTL, which takes precedence over **Harnesses → Work timeout**. Labels and Temporary bubbles usually fade after 5.5 seconds, or up to 18 seconds for approval. While Active can last until the TTL expires. Done text lasts up to four seconds. Always Visible shows Idle between events. A later update can replace a message sooner.

The listener accepts unauthenticated requests only on IPv4 loopback. Keep the sender and Sidestep on the same machine. Sidestep v1.1.0.1 filters Codex, Codex CLI, Codex Desktop and Claude Code messages before delivery to the UI. Only the fixed messages paired with their preset states pass through. Other text from those sources falls back to the generic status. Other clients can supply public captions. Keep prompts, tool output, commands and paths out of every payload.

Most Codex hooks run in the background. [Codex `Stop`](HOOKS.md#codex-cli-and-desktop) runs synchronously so `codex exec` waits for the handler before exiting. Synchronous hooks may briefly wait for Node startup and delivery. The receiver limits stdin to 2 MiB and 350 ms, and caps the HTTP exchange at 100 ms. The destination is always `127.0.0.1` without proxies or redirects. Invalid JSON, unsupported event names and unavailable listeners are silent no-ops with exit code 0. Gemini receives a neutral `{}` on stdout. The other presets output nothing.

## Check the connection

On your own test profile with the listener enabled, send this example from PowerShell. The hook exits silently even if delivery fails.

```powershell
'{"hook_event_name":"UserPromptSubmit","session_id":"example","prompt":"demo"}' | node .\adapters\hook.cjs codex
Start-Sleep -Seconds 3
'{"hook_event_name":"Stop","session_id":"example","stop_hook_active":false}' | node .\adapters\hook.cjs codex
```

If nothing appears, test the [raw HTTP request](../docs/USAGE.md#send-a-local-event). A successful raw request but no hook activity suggests checking Node availability, the script path, the client's port environment and active hook definitions. A working synthetic event confirms the adapter path only. Try a real local turn to verify that the client invokes the command.

## Generic notifications

For a fixed status without parsing stdin, run `node adapters/notify.cjs build working 10` or the existing `sh adapters/notify.sh build done` with a POSIX shell and curl. Both are silent and use a 250 ms network deadline. See the [local API contract](../docs/USAGE.md#send-a-local-event) for states and session expiry.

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
