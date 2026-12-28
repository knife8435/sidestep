# Windows hook reference

Start with the [adapter setup and TTLs](README.md). Run the client on the same Windows PC as Sidestep. Enable **Harnesses → Local API** and optionally **Activity → Bubbles**. Choose one preset below and change every `C:/Sidestep/adapters/` to your local path. Review the commands, then merge only the wanted entries into one settings file. Keep existing hooks and remove only your additions to disconnect.

Each command receives a JSON object on stdin. For example, the Codex input fragment `{"hook_event_name":"PostModelRequest","status":"failed"}` maps to `error`. Never pipe the original payload directly to `/state` as it can contain prompts, file paths and tool output. Sidestep's `thinking` state represents a stage of work inferred from events.

## Codex CLI and desktop

Merge [codex/hooks.json](codex/hooks.json) into `%USERPROFILE%\.codex\hooks.json` or `%CODEX_HOME%\hooks.json` if set. For one trusted project, use `.codex\hooks.json`. Codex also reads inline `[hooks]` in `config.toml` and system hooks in `%ProgramData%\OpenAI\Codex\hooks.json`. Register each command once across all sources.

In the CLI open `/hooks`. In the app open **Settings → Hooks**. Review new or changed commands and start a fresh **local** turn. Trust is tied to the exact definition. Check for disabled hooks, duplicate commands, old executable paths or `[features]` with `hooks = false`. Cloud orchestration does not run local command hooks, even with computer access. See [OpenAI’s hook reference](https://learn.chatgpt.com/docs/hooks).

Each `hooks.<event>[]` group contains a `hooks` array of command handlers. If an older client rejects model-attempt events, omit both `PreModelRequest` and `PostModelRequest` before merging. The shell command runs from the session directory. `async` requests background execution and `timeout` uses seconds. Independent invocations can finish out of order.

Keep `Stop` synchronous. A one-shot `codex exec` run can exit before a background handler sends `done`. If you use an older preset, remove `"async": true` from Sidestep’s `Stop` handler only and review the changed command in Codex.

Input includes `hook_event_name`, `session_id`, `cwd`, `transcript_path`, `model` and a turn identifier for turn events. A model attempt can be retried within a turn.

| Event | Relevant input | Sidestep |
| --- | --- | --- |
| `UserPromptSubmit` | `prompt` | `working` |
| `PreToolUse` / `PostToolUse` | `tool_name`, `tool_input`, `tool_use_id`, then `tool_response` | `working` / `thinking` |
| `PreModelRequest` | `model`, `turn_id` | `thinking` |
| `PostModelRequest` | `status` | `failed` → `error`, `cancelled` → `interrupted`, ignore `completed` |
| `PermissionRequest` | `tool_name`, `tool_input` | `needs_approval` |
| `Stop` | `stop_hook_active`, `last_assistant_message` | `done` |
| `Interrupt` | `turn_id`, `permission_mode` | `interrupted` |

## Claude Code

Merge [claude/settings.json](claude/settings.json) into `%USERPROFILE%\.claude\settings.json` or `%CLAUDE_CONFIG_DIR%\settings.json` if set. A project can use `.claude\settings.local.json` for a personal copy or `.claude\settings.json` for shared settings. Review with `/hooks` in a new local session. Check `disableAllHooks` and managed policy if the command is absent. See [Claude settings](https://code.claude.com/docs/en/settings) and [hooks](https://code.claude.com/docs/en/hooks).

Each `hooks.<event>[]` group contains a `hooks` array. The preset runs `node` directly with literal `args`, for example `["C:/Sidestep/adapters/hook.cjs", "claude"]`. The timeout is 3 seconds. All handlers request asynchronous execution except `Interrupt`, which runs synchronously.

The shared input includes `hook_event_name`, `session_id`, `cwd` and `transcript_path`.

| Event | Relevant input | Sidestep |
| --- | --- | --- |
| `UserPromptSubmit` | `prompt` | `working` |
| `PreToolUse` / `PostToolUse` | `tool_name`, `tool_input`, then `tool_response` | `working` / `thinking` |
| `PermissionRequest` | `tool_name`, `tool_input` | `needs_approval` |
| `PostToolUseFailure` | `tool_name`, `error`, `is_interrupt` | `interrupted` if interrupted, otherwise `error` |
| `Stop` | `stop_hook_active`, `last_assistant_message` | `done` |
| `StopFailure` | `error`, `error_details` | `error` for an API failure ending the turn |
| `Interrupt` | `source`, `reason` | `interrupted` |

## Google Antigravity

Merge the **top-level** `SidestepHttp` group from [antigravity/hooks.json](antigravity/hooks.json) into `%USERPROFILE%\.gemini\config\hooks.json` or a trusted workspace’s `.agents\hooks.json`. Check `/hooks` in the CLI, or **Customizations → Hooks** in the IDE. See [Antigravity hooks](https://antigravity.google/docs/hooks/) and [configuration discovery](https://antigravity.google/docs/customization-discovery/).

`PreInvocation` and `Stop` contain command handlers directly. Tool events use groups with `"matcher": "*"` and a `hooks` array. The timeout is 2 seconds. The client may wait for the command. Input uses camelCase, including `hookEventName`, `conversationId`, `rootConversationId`, `workspacePaths`, `cwd` and `lastUserInput`.

| Event | Relevant input | Sidestep |
| --- | --- | --- |
| `PreInvocation` | `invocationNum` | `thinking` |
| `PreToolUse` | `toolCall` with `id`, `name`, `args`, and a separate `stepIdx` | `working`, or `needs_approval` for `ask_question` |
| `PostToolUse` | `result`, optional `error` | `thinking` or `error` |
| `Stop` | `executionNum`, `terminationReason`, `fullyIdle` | `ERROR` → `error`, `USER_CANCELED` → `interrupted`. Invocation or token limit → `interrupted`. Otherwise, work still running → `working` and idle → `done`. |

## Gemini CLI

Merge [gemini/settings.json](gemini/settings.json) into `%USERPROFILE%\.gemini\settings.json` or the project's `.gemini\settings.json`. Start a new local CLI session. Each `hooks.<event>[]` group contains a `hooks` array of shell commands. The timeout is **1,500 milliseconds**. The CLI may wait for the handler. Its neutral JSON response is `{}`. See [Gemini CLI hooks](https://github.com/google-gemini/gemini-cli/blob/main/docs/hooks/index.md) and [event schemas](https://github.com/google-gemini/gemini-cli/blob/main/docs/hooks/reference.md).

Input includes `hook_event_name`, `session_id`, `cwd`, `transcript_path` and an ISO `timestamp`.

| Event | Relevant input | Sidestep |
| --- | --- | --- |
| `BeforeAgent` | `prompt` | `working` |
| `BeforeTool` | `tool_name`, `tool_input` | `working` |
| `AfterTool` | `tool_response` | `error` on tool error, otherwise `thinking` |
| `Notification` | `notification_type` | Only `ToolPermission` → `needs_approval` |
| `AfterAgent` | `prompt_response`, `stop_hook_active` | `done` |

## Other clients and platforms

See [other harnesses](OTHER-HARNESSES.md) for Copilot CLI, Aider and compatibility notes. For macOS/Linux planning only, the corresponding user files are `~/.codex/hooks.json`, `~/.claude/settings.json`, `~/.gemini/config/hooks.json` (Antigravity) and `~/.gemini/settings.json` (Gemini CLI). The presets here target Windows.
