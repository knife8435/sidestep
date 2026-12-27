'use strict';

// Windows command-hook receiver. Only allowlisted status text leaves the process.
const { createHash } = require('node:crypto');
const { post } = require('./notify.cjs');

const working = ['working', 'Starting a turn', 300];
const usingTool = ['working', 'Using a tool', 120];
const reviewing = ['thinking', 'Reviewing the result', 90];
const approval = ['needs_approval', 'Waiting for permission', 120];
const interrupted = ['interrupted', 'Turn cancelled', 6];
const failed = ['error', 'Request failed', 7];
const toolFailed = ['error', 'Tool failed', 7];
const done = ['done', 'Turn finished', 5];

function status(source, input, event) {
  switch (source) {
    case 'codex':
    case 'claude':
      switch (input.hook_event_name) {
        case 'UserPromptSubmit': return working;
        case 'PreToolUse': return usingTool;
        case 'PostToolUse': return reviewing;
        case 'PermissionRequest': return approval;
        case 'Interrupt': return interrupted;
        case 'Stop': return done;
        case 'PostToolUseFailure':
          if (source === 'claude') return input.is_interrupt === true ? interrupted : toolFailed;
          return;
        case 'StopFailure': return source === 'claude' ? failed : undefined;
        case 'PreModelRequest':
          if (source === 'codex') return ['thinking', 'Planning the next step', 120];
          return;
        case 'PostModelRequest':
          if (source !== 'codex') return;
          if (input.status === 'failed') return failed;
          if (input.status === 'cancelled') return interrupted;
          return; // A successful model call need not end a turn.
      }
      return;
    case 'antigravity':
      switch (input.hookEventName) {
        case 'PreInvocation': return ['thinking', 'Planning the next step', 120];
        case 'PreToolUse': return input.toolCall?.name === 'ask_question'
          ? ['needs_approval', 'Waiting for input', 120] : usingTool;
        case 'PostToolUse': return input.error ? toolFailed : reviewing;
        case 'Stop':
          switch (input.terminationReason) {
            case 'USER_CANCELED': return interrupted;
            case 'ERROR': return failed;
            case 'MAX_INVOCATIONS':
            case 'MAX_FORCED_INVOCATIONS':
            case 'MAX_TOKEN_BUDGET_EXCEEDED': return ['interrupted', 'Reached a limit', 6];
          }
          if (input.fullyIdle === false) return ['working', 'Finishing background work', 90];
          if (input.fullyIdle === true) return done;
      }
      return;
    case 'gemini':
      switch (input.hook_event_name) {
        case 'BeforeAgent': return working;
        case 'BeforeTool': return usingTool;
        case 'AfterTool': return input.tool_response?.error ? toolFailed : reviewing;
        case 'Notification': return input.notification_type === 'ToolPermission' ? approval : undefined;
        case 'AfterAgent': return done;
      }
      return;
    case 'copilot':
      // Copilot's camelCase format identifies the event in config, not stdin.
      switch (event) {
        case 'userPromptSubmitted': return working;
        case 'postToolUse': return reviewing;
        case 'postToolUseFailure': return toolFailed;
        case 'errorOccurred': return failed;
        case 'agentStop': return ['done', 'Agent stopped', 5];
      }
      return;
    case 'aider': return ['done', 'Ready for your input', 5];
  }
}

function signal(source, input, event) {
  if (!input || typeof input !== 'object' || Array.isArray(input)) return;
  const mapped = status(source, input, event);
  if (!mapped) return;
  const [state, detail, ttl_seconds] = mapped;
  const id = source === 'antigravity' ? input.conversationId :
    source === 'copilot' ? input.sessionId : input.session_id;
  const body = { source, state, detail, ttl_seconds };
  // Keep jobs separate without forwarding a harness identifier or transcript path.
  if (typeof id === 'string' && id.length > 0 && id.length <= 512)
    body.session = createHash('sha256').update(source + '\0' + id).digest('hex').slice(0, 24);
  post(body, undefined, 100);
}

function main() {
  const [source, event] = process.argv.slice(2);
  if (source === 'aider') return signal(source, {});
  if (!['codex', 'claude', 'antigravity', 'gemini', 'copilot'].includes(source)) return;
  // Gemini expects a JSON object even when no decision or context is returned.
  if (source === 'gemini') {
    process.stdout.on('error', () => {});
    process.stdout.write('{}\n');
  }
  if (process.stdin.isTTY) return;
  const chunks = [];
  let size = 0;
  const timer = setTimeout(() => process.stdin.destroy(), 350);
  timer.unref();
  process.stdin.on('error', () => {});
  process.stdin.on('data', chunk => {
    size += chunk.length;
    if (size > 2 * 1024 * 1024) return process.stdin.destroy();
    chunks.push(chunk);
  });
  process.stdin.on('end', () => {
    clearTimeout(timer);
    if (size > 2 * 1024 * 1024) return;
    try {
      signal(source, JSON.parse(Buffer.concat(chunks).toString('utf8').replace(/^\uFEFF/, '')), event);
    } catch { /* Incomplete or unsupported hook input is a silent no-op. */ }
  });
}
main();
