# More Windows integrations

Use [the adapter setup](README.md) first. Enable **Harnesses → Local API** on the PC running the client. The examples assume Node.js is on PATH and the adapters live in `C:/Sidestep/adapters/`. Change that path before use. Only run commands you have reviewed.

## GitHub Copilot CLI

1. Edit a copy of [copilot/sidestep.json](copilot/sidestep.json). Set the first argument of every command to the absolute path of `hook.cjs`. Leave each argument as a separate JSON string, even for paths with spaces.
2. Save the reviewed file as `%USERPROFILE%\.copilot\hooks\sidestep.json` or `%COPILOT_HOME%\hooks\sidestep.json` if that variable is set. For one project, use `<repo>\.github\hooks\sidestep.json` instead. Avoid committing a machine-specific path. Preserve existing entries. Copilot combines sources and can also read repository Claude settings.
3. Start a new local CLI session and submit a prompt. Check for a working status and a turn-end notification. If nothing appears, check CLI warnings, project trust, sandbox access and organization policy. To disconnect, remove just the Sidestep entries.

GitHub’s [hooks reference](https://docs.github.com/en/copilot/reference/hooks-reference) specifies a version-1 JSON file with a `hooks` object of event arrays. The CLI can run `type: "command"` via `exec` and `args` directly. Each entry here has `timeoutSec` set to 3. The CLI may wait for the process to exit. Remote cloud agents cannot reach the pet on your Windows desktop through their own loopback address.

The preset uses **camelCase** event names. Standard input is JSON with `sessionId`, `timestamp` in milliseconds and `cwd`. The event name comes from the preset argument. The PascalCase aliases use a different input schema.

| Event | Additional input from Copilot | Sidestep |
| --- | --- | --- |
| `userPromptSubmitted` | `prompt` | `working` |
| `postToolUse` | `toolName`, `toolArgs`, `toolResult` | `thinking` |
| `postToolUseFailure` | `toolName`, `toolArgs`, `error` string | `error` |
| `errorOccurred` | `error` object, `errorContext`, `recoverable` | `error` |
| `agentStop` | `transcriptPath`, `stopReason`, `stop_hook_active` | `done` (agent stopped) |

The preset leaves permission decisions alone. A failing `preToolUse` command can block a tool. `permissionRequest` can also fire before an automatic decision, so it does not establish that someone is waiting.

## Aider

For one session in PowerShell 7, run the following with your own adapter path.

```powershell
aider --notifications --notifications-command 'node "C:/Sidestep/adapters/hook.cjs" aider'
```

[Aider notifications](https://aider.chat/docs/usage/notifications.html) invoke a command when the response is ready for your input. The command needs no JSON payload. It cannot distinguish prompt submission, tool calls, permissions or failures. Omit both options next time to stop using the adapter.

Aider reads [YAML settings](https://aider.chat/docs/config/aider_conf.html) from `%USERPROFILE%\.aider.conf.yml`, then the repository root and working directory under the same filename. Later files win. The two guides use different spellings for the command key, so the example uses the documented CLI flags.

## Other clients

- **OpenCode** uses server plugins. The [current plugin guide](https://opencode.ai/docs/build/plugins) loads project modules such as `.opencode\plugins\sidestep\index.ts`. The [current server API](https://opencode.ai/docs/build/plugins/server) uses `Plugin.define` with `setup(ctx)`. [OpenCode v1](https://opencode.ai/v1/docs/plugins/) instead loads files like `.opencode\plugins\sidestep.js` and passes `{ event }` to the returned `event` handler. V1 documents `event.type` values including `session.idle`, `session.error`, `permission.asked` and `permission.replied`, plus separate `tool.execute.before` and `tool.execute.after` callbacks. Compatibility of those names with the current API remains unconfirmed. No OpenCode preset is provided.
- The [Cursor hooks link](https://cursor.com/docs/agent/hooks) and [Windsurf hooks link](https://docs.windsurf.com/windsurf/cascade/hooks) redirected to Grok Build and Devin documentation respectively during review. No client-specific files or events were assumed for these products.

**macOS/Linux reference only.** Copilot CLI uses `~/.copilot/hooks/*.json` or `$COPILOT_HOME/hooks/*.json`. Aider uses `~/.aider.conf.yml` with the same project precedence. OpenCode’s project directory is `.opencode/plugins/`. The Windows preset calls `node.exe`.
