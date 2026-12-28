//! Coarse, local reactions to optional Codex command hooks.
use serde::Deserialize;
use serde_json::value::RawValue;
use std::io::{BufRead, BufReader, Read};

const MAX_BYTES: u64 = 2 * 1024 * 1024;

pub const EVENTS: [&str; 4] = [
    "PreModelRequest",
    "PostModelRequest",
    "PreToolUse",
    "PostToolUse",
];

#[derive(Deserialize)]
struct Fields {
    hook_event_name: String,
    tool_name: Option<Box<RawValue>>,
    status: Option<Box<RawValue>>,
}

/// Return a fixed native signal. Prompts, command text, paths, identifiers and
/// tool output never leave this function. Unknown input is ignored quietly.
pub fn signal(input: impl Read) -> Option<&'static str> {
    // Stream past ignored fields instead of holding an entire hook payload.
    // Serde also accepts positional arrays for structs. Only named fields
    // in an object are meaningful here.
    let mut reader = BufReader::new(input.take(MAX_BYTES + 1));
    loop {
        let bytes = reader.fill_buf().ok()?;
        match bytes
            .iter()
            .find(|b| !matches!(b, b' ' | b'\n' | b'\r' | b'\t'))
        {
            Some(b'{') => break,
            Some(_) => return None,
            None if bytes.is_empty() => return None,
            None => {
                let len = bytes.len();
                reader.consume(len);
            }
        }
    }
    let fields: Fields = serde_json::from_reader(&mut reader).ok()?;
    if reader.get_ref().limit() == 0 {
        return None;
    }
    match fields.hook_event_name.as_str() {
        "PreModelRequest" => Some("thinking"),
        "PostModelRequest" => match decoded(fields.status.as_deref()).as_deref() {
            Some("failed") => Some("failed"),
            Some("cancelled") => Some("interrupted"),
            _ => None,
        },
        "PreToolUse" => Some(classify_tool(
            decoded(fields.tool_name.as_deref()).as_deref(),
        )),
        "PostToolUse" => Some("reviewing"),
        _ => None,
    }
}

fn decoded(raw: Option<&RawValue>) -> Option<String> {
    serde_json::from_str(raw?.get()).ok()
}

// Codex names shell-backed reads Bash too. Classification uses the declared
// tool name only. Hosted web search may bypass command hooks entirely.
fn classify_tool(tool_name: Option<&str>) -> &'static str {
    match tool_name {
        Some("Bash" | "exec_command" | "shell" | "shell_command") => "running",
        Some(
            "Read"
            | "read_file"
            | "read_text_file"
            | "read_multiple_files"
            | "mcp__filesystem__read_file"
            | "mcp__filesystem__read_text_file"
            | "mcp__filesystem__read_multiple_files",
        ) => "reading",
        Some(
            "apply_patch"
            | "Edit"
            | "Write"
            | "edit_file"
            | "write_file"
            | "mcp__filesystem__edit_file"
            | "mcp__filesystem__write_file",
        ) => "editing",
        Some(
            "WebSearch" | "web_search" | "mcp__web__search" | "mcp__brave_search__brave_web_search",
        ) => "searching",
        _ => "working",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn escaped_model_status_matches_the_decoded_string() {
        for (status, expected) in [
            (r#"fa\u0069led"#, Some("failed")),
            (r#"\u0063ancelled"#, Some("interrupted")),
            (r#"\u0063ompleted"#, None),
        ] {
            let payload =
                format!(r#"{{"hook_event_name":"PostModelRequest","status":"{status}"}}"#);
            assert_eq!(signal(payload.as_bytes()), expected);
        }
    }

    #[test]
    fn only_generic_signals_leave_the_mapper() {
        for (event, tool, status, expected) in [
            ("PreModelRequest", "", "", Some("thinking")),
            ("PostModelRequest", "", "failed", Some("failed")),
            ("PostModelRequest", "", "cancelled", Some("interrupted")),
            ("PostModelRequest", "", "completed", None),
            ("PostModelRequest", "", "future-value", None),
            ("PreToolUse", "Bash", "", Some("running")),
            ("PreToolUse", "shell_command", "", Some("running")),
            ("PreToolUse", "Read", "", Some("reading")),
            ("PreToolUse", "apply_patch", "", Some("editing")),
            (
                "PreToolUse",
                "mcp__filesystem__read_file",
                "",
                Some("reading"),
            ),
            ("PreToolUse", "read_file", "", Some("reading")),
            ("PreToolUse", "web_search", "", Some("searching")),
            (
                "PreToolUse",
                "mcp__brave_search__brave_web_search",
                "",
                Some("searching"),
            ),
            ("PreToolUse", "mcp__secret__path", "", Some("working")),
            ("PostToolUse", "Bash", "", Some("reviewing")),
            ("Stop", "", "", None),
        ] {
            let input = json!({
                "hook_event_name": event, "tool_name": tool, "status": status,
                "prompt": "private prompt", "tool_input": { "command": "private command" },
                "tool_response": "private response", "cwd": "private path", "session_id": "private id"
            }).to_string();
            assert_eq!(signal(input.as_bytes()), expected);
        }
    }

    #[test]
    fn malformed_tool_names_use_the_generic_activity() {
        for name in [
            json!(""),
            json!(" Bash "),
            json!("unknown"),
            json!(4),
            json!({"command": "Bash"}),
            json!(["Bash"]),
            json!(null),
        ] {
            let input = json!({"hook_event_name": "PreToolUse", "tool_name": name});
            assert_eq!(signal(input.to_string().as_bytes()), Some("working"));
        }
        assert_eq!(
            signal(br#"{"hook_event_name":"PreToolUse"}"#.as_slice()),
            Some("working")
        );
        for (escaped_name, expected) in [
            (r#"\u0042ash"#, "running"),
            (r#"R\u0065ad"#, "reading"),
            (r#"apply_\u0070atch"#, "editing"),
            (r#"web_\u0073earch"#, "searching"),
        ] {
            let input =
                format!(r#"{{"hook_event_name":"PreToolUse","tool_name":"{escaped_name}"}}"#);
            assert_eq!(signal(input.as_bytes()), Some(expected));
        }
    }

    #[test]
    fn large_ignored_fields_never_supply_a_tool_or_message() {
        let mut input = format!(
            r#"{}{{"prompt":"{}","hook_event_name":"PreToolUse","tool_input":{{"tool_name":"Edit","file_path":"fixture","reasoning":"fixture"}}}}"#,
            " ".repeat(8200),
            "x".repeat(40960)
        );
        input.push_str(&" ".repeat(MAX_BYTES as usize - input.len()));
        assert_eq!(signal(input.as_bytes()), Some("working"));
        input.push(' ');
        assert_eq!(signal(input.as_bytes()), None);
    }

    #[test]
    fn invalid_missing_and_oversized_payloads_are_ignored() {
        for input in [
            "",
            "{",
            "null",
            "[]",
            r#"["PreToolUse","Bash","failed"]"#,
            r#"{"hook_event_name":"PreToolUse","tool_name":"Bash"} {}"#,
            r#"{"tool_input":{"hook_event_name":"PostToolUse"}}"#,
            r#"{"hook_event_name":"PostModelRequest","status":{"message":"failed"}}"#,
            "{}",
            r#"{"hook_event_name":"PostModelRequest","status":7}"#,
            r#"{"hook_event_name":"PostModelRequest"}"#,
            r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_name":"other"}"#,
        ] {
            assert_eq!(signal(input.as_bytes()), None, "{input:?}");
        }
        let input = format!(
            r#"{{"hook_event_name":"PostToolUse","tool_response":"{}"}}"#,
            "a".repeat(MAX_BYTES as usize)
        );
        assert_eq!(signal(input.as_bytes()), None);
    }
}
