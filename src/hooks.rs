//! Optional native client connections. Inspection never writes. Only a
//! user-confirmed change edits a client file, with an adjacent backup. The
//! installed command sends a fixed signal to the Rust window and exits.
#[path = "hooks/json.rs"]
mod json;
#[cfg(test)]
#[path = "hooks/tests.rs"]
mod tests;

use json::Node;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::ptr::null;
use std::sync::Mutex;
use windows_sys::core::GUID;
use windows_sys::Win32::{
    Foundation::SYSTEMTIME,
    Globalization::{CompareStringOrdinal, CSTR_EQUAL},
    Storage::FileSystem::{
        GetFileAttributesW, MoveFileW, ReplaceFileW, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, INVALID_FILE_ATTRIBUTES,
    },
    System::{Com::CoCreateGuid, SystemInformation::GetSystemTime},
};

type Result<T> = std::result::Result<T, String>;
const LIMIT: usize = 4 * 1024 * 1024;
const BAD_JSON: &str =
    "The agent settings must be valid UTF-8 JSON without comments or duplicate keys.";
const BAD_SHAPE: &str = "The agent uses a hook layout Sidestep cannot safely edit.";
const TOO_LARGE: &str = "This settings file is too large for Sidestep to edit safely.";
const CHANGED: &str = "Another app changed these settings. Try again after it finishes saving.";
const BAD_PATH: &str = "Choose a local absolute Windows path for the connection.";
const LINK: &str = "Sidestep cannot change settings through a symbolic link or junction.";
const CODEX_DETAIL: &str = "--codex-event";

#[derive(Copy, Clone, PartialEq)]
enum Mode {
    Inspect,
    Connect,
    Disconnect,
}

#[derive(Copy, Clone, PartialEq)]
enum Scope {
    Connection,
    CodexDetails,
}

fn validate(agent: &str) -> Result<()> {
    if matches!(agent, "codex" | "claude" | "antigravity") {
        Ok(())
    } else {
        Err("Unknown coding agent.".into())
    }
}

fn local(path: &Path) -> Result<PathBuf> {
    let raw = path.to_str().ok_or(BAD_PATH)?;
    let text = raw.strip_prefix(r"\\?\").unwrap_or(raw);
    let bytes = text.as_bytes();
    if bytes.len() < 3
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || !matches!(bytes[2], b'/' | b'\\')
        || text[2..]
            .chars()
            .any(|c| c.is_control() || "\":<>|*?".contains(c))
    {
        return Err(BAD_PATH.into());
    }
    std::path::absolute(text).map_err(io_err)
}

pub(crate) fn client_path(agent: &str, home: &Path, setting: &str) -> Result<PathBuf> {
    validate(agent)?;
    let path = if agent == "antigravity" {
        home.join(".gemini").join("config").join("hooks.json")
    } else {
        let root = if setting.trim().is_empty() {
            home.join(format!(".{agent}"))
        } else if setting == "~" {
            home.to_owned()
        } else if setting.starts_with("~/") || setting.starts_with("~\\") {
            home.join(&setting[2..])
        } else {
            PathBuf::from(setting)
        };
        root.join(if agent == "codex" {
            "hooks.json"
        } else {
            "settings.json"
        })
    };
    local(&path)
}

pub fn default_path(agent: &str) -> Result<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .filter(|s| !s.is_empty())
        .ok_or(BAD_PATH)?;
    let setting = match agent {
        "codex" => std::env::var("CODEX_HOME").unwrap_or_default(),
        "claude" => std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default(),
        _ => String::new(),
    };
    client_path(agent, Path::new(&home), &setting)
}

pub fn connected(agent: &str, path: &Path, exe: &Path) -> bool {
    apply(agent, path, exe, Mode::Inspect, Scope::Connection).unwrap_or(false)
}

pub fn change(agent: &str, path: &Path, exe: &Path, connect: bool) -> Result<()> {
    set(agent, path, exe, connect, Scope::Connection)
}

pub fn codex_details(path: &Path, exe: &Path) -> bool {
    apply("codex", path, exe, Mode::Inspect, Scope::CodexDetails).unwrap_or(false)
}

pub fn change_codex_details(path: &Path, exe: &Path, connect: bool) -> Result<()> {
    set("codex", path, exe, connect, Scope::CodexDetails)
}

fn set(agent: &str, path: &Path, exe: &Path, connect: bool, scope: Scope) -> Result<()> {
    apply(
        agent,
        path,
        exe,
        if connect {
            Mode::Connect
        } else {
            Mode::Disconnect
        },
        scope,
    )
    .map(|_| ())
}

fn executable(agent: &str, path: &Path) -> Result<String> {
    let exe = local(path)?;
    // A hook persists an absolute command. Keep the accepted names stable
    // across updates and decline browser-generated duplicate filenames.
    let name = exe.file_name().ok_or(BAD_PATH)?;
    if !(name.eq_ignore_ascii_case("Sidestep.exe")
        || cfg!(feature = "standalone")
            && name.eq_ignore_ascii_case("Sidestep-Portable-win-x64.exe"))
    {
        return Err(if cfg!(feature = "standalone") {
            "Connections require a stable path to Sidestep-Portable-win-x64.exe or Sidestep.exe."
        } else {
            "Connections require a stable path to Sidestep.exe."
        }
        .into());
    }
    let text = exe.to_str().ok_or(BAD_PATH)?;
    // Claude uses a literal argv array. Other clients interpret commands in
    // a shell, including expansions that remain active inside double quotes.
    if agent != "claude" && text.contains(['%', '!', '$', '\x60']) {
        return Err(
            "The Sidestep path contains a character that the agent's shell could expand.".into(),
        );
    }
    Ok(text.to_owned())
}

fn apply(agent: &str, path: &Path, exe: &Path, mode: Mode, scope: Scope) -> Result<bool> {
    static GATE: Mutex<()> = Mutex::new(());
    validate(agent)?;
    let path = local(path)?;
    let exe = executable(agent, exe)?;
    // PowerShell also treats these characters as double-quote delimiters.
    // Still let users inspect and remove an older registration at this path.
    if mode == Mode::Connect
        && agent == "codex"
        && exe.contains(['\u{201c}', '\u{201d}', '\u{201e}'])
    {
        return Err(
            "The Sidestep path contains a quotation mark interpreted by PowerShell.".into(),
        );
    }
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("json"))
    {
        return Err("The connection requires a JSON settings file.".into());
    }
    let _guard = GATE.lock().map_err(|_| CHANGED)?;
    reject_links(&path)?;
    let original = read_file(&path)?;
    let raw = original.as_deref().unwrap_or_default();
    let (bom, data) = match raw.strip_prefix(b"\xef\xbb\xbf") {
        Some(bytes) => ("\u{feff}", bytes),
        None => ("", raw),
    };
    let mut source = std::str::from_utf8(data).map_err(|_| BAD_JSON)?;
    if source.trim_matches([' ', '\r', '\n', '\t']).is_empty() {
        if mode != Mode::Connect {
            return Ok(false);
        }
        source = "{\r\n}\r\n";
    }
    let mut root = Node::parse(source)?;
    let (connected, changed) = merge(&mut root, source, agent, &exe, mode, scope)?;
    if !changed || mode == Mode::Inspect {
        return Ok(connected);
    }
    let next = root.render(source);
    if next.len() + bom.len() > LIMIT {
        return Err(TOO_LARGE.into());
    }

    // Reparse and inspect the final document before touching the file.
    let mut check = Node::parse(&next)?;
    let (installed, _) = merge(&mut check, &next, agent, &exe, Mode::Inspect, scope)?;
    if installed != (mode == Mode::Connect) {
        return Err(BAD_SHAPE.into());
    }
    if mode == Mode::Connect && scope == Scope::Connection && agent == "codex" {
        let (details, _) = merge(
            &mut check,
            &next,
            agent,
            &exe,
            Mode::Inspect,
            Scope::CodexDetails,
        )?;
        if !details {
            return Err(BAD_SHAPE.into());
        }
    }
    replace(
        &path,
        original.as_deref(),
        format!("{bom}{next}").as_bytes(),
    )?;
    Ok(installed)
}

fn events(agent: &str) -> &'static [(&'static str, &'static str)] {
    const STANDARD: &[(&str, &str)] = &[
        ("UserPromptSubmit", "working"),
        ("Stop", "done"),
        ("PermissionRequest", "waiting"),
        ("Interrupt", "interrupted"),
        ("StopFailure", "failed"),
    ];
    match agent {
        "antigravity" => &[("PreInvocation", "working"), ("Stop", "done")],
        "claude" => STANDARD,
        _ => &STANDARD[..4],
    }
}

fn command(agent: &str, exe: &str, state: &str) -> String {
    match agent {
        "claude" => exe.to_string(),
        "codex" => {
            // PowerShell parses a leading quoted path as a string expression.
            // Leave the validated drive root bare so both cmd and PowerShell
            // read the whole path as one command, even when it contains spaces.
            let path = exe.replace('\\', "/");
            let (drive, rest) = path.split_at(3);
            if state == CODEX_DETAIL {
                format!(r#"{drive}"{rest}" {CODEX_DETAIL}"#)
            } else {
                format!(r#"{drive}"{rest}" --signal {agent} {state}"#)
            }
        }
        _ => format!("\"{exe}\" --signal {agent} {state}"),
    }
}

fn entry(agent: &str, exe: &str, state: &str) -> String {
    let cmd = serde_json::to_string(&command(agent, exe, state)).expect("string quoting");
    let mut hook = format!(r#"{{"type":"command","command":{cmd}"#);
    if agent == "claude" {
        hook.push_str(&format!(r#","args":["--signal","claude","{state}"]"#));
    }
    // Keep extra stages in order. A one-shot codex exec can also exit before
    // an asynchronous Stop runs.
    if agent != "antigravity" && !(agent == "codex" && matches!(state, "done" | CODEX_DETAIL)) {
        hook.push_str(r#","async":true"#);
    }
    hook.push_str(r#","timeout":3}"#);
    if agent == "antigravity" {
        hook
    } else {
        format!(r#"{{"hooks":[{hook}]}}"#)
    }
}

fn same_command(actual: &str, expected: &str) -> bool {
    if actual.eq_ignore_ascii_case(expected) {
        return true;
    }
    if actual.is_ascii() && expected.is_ascii() {
        return false;
    }
    let actual: Vec<u16> = actual.encode_utf16().collect();
    let expected: Vec<u16> = expected.encode_utf16().collect();
    // SAFETY: both strings are bounded by LIMIT and passed with explicit lengths.
    unsafe {
        CompareStringOrdinal(
            actual.as_ptr(),
            actual.len() as i32,
            expected.as_ptr(),
            expected.len() as i32,
            1,
        ) == CSTR_EQUAL
    }
}

fn owns(node: &Node, agent: &str, exe: &str, state: &str) -> bool {
    if !node.field("type").is_some_and(|v| v.string("command"))
        || !node
            .field("timeout")
            .is_some_and(|v| v.kind == b'#' && v.text == "3")
        || !node.field("command").is_some_and(|v| {
            v.kind == b'"'
                && (same_command(&v.text, &command(agent, exe, state))
                    || (agent == "codex"
                        && state != CODEX_DETAIL
                        && same_command(
                            &v.text,
                            &format!("\"{}\" --signal codex {state}", exe.replace('\\', "/")),
                        )))
        })
    {
        return false;
    }
    // Recognize both pre-async and current commands. A customized command or
    // wrapper is owned by the user and must survive a disconnect.
    let background = node.field("async");
    if background.is_some_and(|v| agent == "antigravity" || v.kind != b't') {
        return false;
    }
    let count = node.items.len() - usize::from(background.is_some());
    if agent != "claude" {
        return count == 3;
    }
    count == 4
        && node.field("args").is_some_and(|v| {
            v.kind == b'['
                && v.items.len() == 3
                && v.items[0].string("--signal")
                && v.items[1].string("claude")
                && v.items[2].string(state)
        })
}

fn handlers(
    list: &mut Node,
    agent: &str,
    exe: &str,
    state: &str,
    mode: Mode,
) -> Result<(bool, bool)> {
    if list.kind != b'[' {
        return Err(BAD_SHAPE.into());
    }
    let mut present = false;
    let mut changed = false;
    for item in &mut list.items {
        if item.kind != b'{' {
            return Err(BAD_SHAPE.into());
        }
        if agent == "antigravity" {
            if owns(item, agent, exe, state) {
                present = true;
                item.removed = mode == Mode::Disconnect;
                changed |= item.removed;
            }
            continue;
        }
        let standard = item.items.len() == 1;
        let hooks = item
            .field_mut("hooks")
            .filter(|v| v.kind == b'[')
            .ok_or(BAD_SHAPE)?;
        let mut removed = false;
        for action in &mut hooks.items {
            if action.kind != b'{' {
                return Err(BAD_SHAPE.into());
            }
            if !standard {
                continue;
            }
            if owns(action, agent, exe, state)
                || (state == "interrupted" && owns(action, agent, exe, "idle"))
            {
                // Keep old registrations discoverable for Disconnect. On an
                // explicit Connect, replace them only if no current one exists.
                let upgrade = mode == Mode::Connect
                    && agent == "codex"
                    && ((state == "done" && action.field("async").is_some())
                        || action
                            .field("command")
                            .is_some_and(|c| c.text.starts_with('"')));
                present |= !upgrade;
                if mode == Mode::Disconnect || upgrade {
                    removed = true;
                    action.removed = true;
                    changed = true;
                }
            }
        }
        if removed && hooks.empty() {
            item.removed = true;
        }
    }
    if mode == Mode::Disconnect && present && list.empty() {
        list.removed = true;
    }
    Ok((present, changed))
}

fn merge(
    root: &mut Node,
    source: &str,
    agent: &str,
    exe: &str,
    mode: Mode,
    scope: Scope,
) -> Result<(bool, bool)> {
    if root.kind != b'{' {
        return Err(BAD_SHAPE.into());
    }
    let group_name = if agent == "antigravity" {
        "Sidestep"
    } else {
        "hooks"
    };
    let mut group = root.field_mut(group_name);
    if group.as_ref().is_some_and(|v| v.kind != b'{') {
        return Err(BAD_SHAPE.into());
    }
    let mut connected = true;
    let mut changed = false;
    let mut missing = Vec::new();
    let include_details =
        agent == "codex" && (scope == Scope::CodexDetails || mode != Mode::Inspect);
    let base = events(agent)
        .iter()
        .copied()
        .filter(|_| scope == Scope::Connection);
    let details = sidestep_core::codex::EVENTS
        .into_iter()
        .filter(|_| include_details)
        .map(|event| (event, CODEX_DETAIL));
    for (event, state) in base.chain(details) {
        let mut list = group.as_deref_mut().and_then(|v| v.field_mut(event));
        let (present, edited) = match list.as_deref_mut() {
            Some(value) => handlers(value, agent, exe, state, mode)?,
            None => (false, false),
        };
        changed |= edited;
        connected &= present;
        if mode == Mode::Connect && !present {
            let item = entry(agent, exe, state);
            if let Some(list) = list {
                list.added.push(item);
            } else {
                missing.push(format!("\"{event}\": [{item}]"));
            }
            changed = true;
        }
    }
    if let Some(group) = group {
        group.added.extend(missing);
        if mode == Mode::Disconnect && changed && group.empty() {
            group.removed = true;
        }
    } else if !missing.is_empty() {
        let newline = if source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let step = if source.contains("\n\t") { "\t" } else { "  " };
        let items = missing.join(&format!(",{newline}{step}{step}"));
        root.added.push(format!(
            "\"{group_name}\": {{{newline}{step}{step}{items}{newline}{step}}}"
        ));
    }
    Ok((connected, changed))
}

fn io_err(e: io::Error) -> String {
    e.to_string()
}

fn reject_links(path: &Path) -> Result<()> {
    let mut cursor = PathBuf::new();
    for component in path.components() {
        cursor.push(component);
        if !matches!(component, std::path::Component::Normal(_)) {
            continue;
        }
        // Read the attributes directly, as opening every ancestor requires
        // more access than traversing it on a restricted Windows profile.
        let name = wide(&cursor);
        // SAFETY: The nul-terminated name remains live for this call.
        let flags = unsafe { GetFileAttributesW(name.as_ptr()) };
        if flags == INVALID_FILE_ATTRIBUTES {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::NotFound {
                break;
            }
            return Err(format!("{} ({})", err, cursor.display()));
        }
        if flags & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(LINK.into());
        }
    }
    Ok(())
}

fn open_read(path: &Path, sharing: u32) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(sharing)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::other(LINK));
    }
    Ok(file)
}

fn read_file(path: &Path) -> Result<Option<Vec<u8>>> {
    let input = match open_read(path, FILE_SHARE_READ) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err(e)),
    };
    let size = input.metadata().map_err(io_err)?.len();
    if size > LIMIT as u64 {
        return Err(TOO_LARGE.into());
    }
    let mut bytes = Vec::with_capacity(size as usize);
    input
        .take(size + 1)
        .read_to_end(&mut bytes)
        .map_err(io_err)?;
    if bytes.len() != size as usize {
        return Err(CHANGED.into());
    }
    Ok(Some(bytes))
}

fn wide(path: &Path) -> Vec<u16> {
    // Input has already passed local(), including drive/absolute-path checks.
    r"\\?\"
        .encode_utf16()
        .chain(path.as_os_str().encode_wide())
        .chain(Some(0))
        .collect()
}

fn unique() -> Result<String> {
    let mut id = GUID::default();
    // SAFETY: The GUID is a writable local value.
    if unsafe { CoCreateGuid(&mut id) } < 0 {
        return Err("Could not create a temporary settings file name.".into());
    }
    Ok(format!(
        "{:08x}{:04x}{:04x}{:016x}",
        id.data1,
        id.data2,
        id.data3,
        u64::from_be_bytes(id.data4)
    ))
}

fn replace(path: &Path, original: Option<&[u8]>, result: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or(BAD_PATH)?;
    let id = unique()?;
    let temp = dir.join(format!(".sidestep-{id}.tmp"));
    fs::create_dir_all(dir).map_err(io_err)?;
    reject_links(path)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(&temp)
        .map_err(io_err)?;
    let written = file
        .write_all(result)
        .and_then(|_| file.sync_all())
        .map_err(io_err);
    drop(file);
    let operation = written.and_then(|()| {
        reject_links(path)?;
        let to = wide(path);
        let from = wide(&temp);
        if let Some(bytes) = original {
            // Deny new writers and compare every byte while the replacement
            // and backup are prepared. A concurrent edit cancels the operation.
            let mut held = open_read(path, FILE_SHARE_READ | FILE_SHARE_DELETE).map_err(io_err)?;
            if held.metadata().map_err(io_err)?.len() != bytes.len() as u64 {
                return Err(CHANGED.into());
            }
            let mut block = [0u8; 8192];
            for expected in bytes.chunks(block.len()) {
                let slice = &mut block[..expected.len()];
                held.read_exact(slice).map_err(|_| CHANGED)?;
                if slice != expected {
                    return Err(CHANGED.into());
                }
            }

            let mut t = SYSTEMTIME::default();
            // SAFETY: GetSystemTime initializes a writable SYSTEMTIME.
            unsafe {
                GetSystemTime(&mut t);
            }
            let mut backup = path.as_os_str().to_os_string();
            backup.push(format!(
                ".sidestep-{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}-{}.bak",
                t.wYear,
                t.wMonth,
                t.wDay,
                t.wHour,
                t.wMinute,
                t.wSecond,
                t.wMilliseconds,
                &id[..8]
            ));
            let bak = wide(Path::new(&backup));
            // SAFETY: Paths are absolute nul-terminated arrays held until the
            // synchronous replacement completes. No callbacks or extra flags.
            if unsafe { ReplaceFileW(to.as_ptr(), from.as_ptr(), bak.as_ptr(), 0, null(), null()) }
                == 0
            {
                return Err(io_err(io::Error::last_os_error()));
            }
        } else {
            // MoveFileW never overwrites a settings file created in the interim.
            // SAFETY: Both path arrays outlive the synchronous call.
            if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
                return Err(io_err(io::Error::last_os_error()));
            }
        }
        Ok(())
    });
    if operation.is_err() {
        let _ = fs::remove_file(temp);
    }
    operation
}
