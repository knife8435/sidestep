//! Only synthetic folders are used here. No client is opened or queried.
use super::*;
use serde_json::{json, Value};

const AGENTS: [&str; 3] = ["codex", "claude", "antigravity"];

struct Fixture {
    root: PathBuf,
    path: PathBuf,
    exe: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("Sidestep-Hooks-{}", unique().unwrap()));
        fs::create_dir(&root).unwrap();
        let path = root.join("client").join("nested").join("settings.json");
        let exe = root
            .join("Pet & Play (A) O'Brien 猫")
            .join(if cfg!(feature = "standalone") {
                "Sidestep-Portable-win-x64.exe"
            } else {
                "Sidestep.exe"
            });
        Self { root, path, exe }
    }

    fn write(&self, data: impl AsRef<[u8]>) {
        fs::create_dir_all(self.path.parent().unwrap()).unwrap();
        fs::write(&self.path, data).unwrap();
    }

    fn contents(&self) -> String {
        fs::read_to_string(&self.path).unwrap()
    }

    fn backups(&self) -> Vec<Vec<u8>> {
        let mut backups = Vec::new();
        for entry in fs::read_dir(self.path.parent().unwrap()).unwrap() {
            let path = entry.unwrap().path();
            if path != self.path {
                let name = path.file_name().unwrap().to_str().unwrap();
                assert!(
                    name.starts_with("settings.json.sidestep-") && name.ends_with(".bak"),
                    "{name}"
                );
                backups.push(fs::read(path).unwrap());
            }
        }
        backups
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.root)
            .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
        {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

fn mappings(contents: &str, agent: &str, exe: &Path) {
    let value: Value = serde_json::from_str(contents.trim_start_matches('\u{feff}')).unwrap();
    let direct = agent == "antigravity";
    let event = &value[if direct { "Sidestep" } else { "hooks" }];
    let mut expected = vec![
        (
            if direct {
                "PreInvocation"
            } else {
                "UserPromptSubmit"
            },
            "working",
        ),
        ("Stop", "done"),
    ];
    if !direct {
        expected.push(("PermissionRequest", "waiting"));
        expected.push(("Interrupt", "interrupted"));
    }
    if agent == "claude" {
        expected.push(("StopFailure", "failed"));
    } else if agent == "codex" {
        expected.extend(sidestep_core::codex::EVENTS.map(|event| (event, CODEX_DETAIL)));
    }
    assert_eq!(event.as_object().unwrap().len(), expected.len());
    for (name, state) in expected {
        assert_eq!(event[name].as_array().unwrap().len(), 1);
        let mut hook = &event[name][0];
        if !direct {
            assert_eq!(hook["hooks"].as_array().unwrap().len(), 1);
            hook = &hook["hooks"][0];
        }
        assert_eq!(hook["type"], "command");
        assert_eq!(hook["timeout"], 3);
        if direct || (agent == "codex" && (name == "Stop" || state == CODEX_DETAIL)) {
            assert!(hook.get("async").is_none());
        } else {
            assert_eq!(hook["async"], true);
        }
        let exe = exe.to_str().unwrap();
        if agent == "claude" {
            assert_eq!(hook["command"], exe);
            assert_eq!(hook["args"], json!(["--signal", "claude", state]));
        } else {
            let program = if agent == "codex" {
                format!(
                    "{}\"{}\"",
                    &exe.replace('\\', "/")[..3],
                    exe[3..].replace('\\', "/")
                )
            } else {
                format!("\"{exe}\"")
            };
            let args = if state == CODEX_DETAIL {
                CODEX_DETAIL.into()
            } else {
                format!("--signal {agent} {state}")
            };
            assert_eq!(hook["command"], format!("{program} {args}"));
            assert!(hook.get("args").is_none());
        }
    }
}

#[test]
fn codex_command_runs_in_windows_shells() {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    let f = Fixture::new();
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
    fs::create_dir_all(f.exe.parent().unwrap()).unwrap();
    // where.exe echoes each argument that names a file in our temporary
    // directory. It cannot signal the user's running Sidestep instance.
    fs::copy(system.join("where.exe"), &f.exe).unwrap();
    let base_args = ["--signal", "codex", "working"];
    for arg in base_args.into_iter().chain([CODEX_DETAIL]) {
        fs::write(f.root.join(arg), []).unwrap();
    }
    change("codex", &f.path, &f.exe, true).unwrap();
    let config: Value = serde_json::from_str(&f.contents()).unwrap();
    for (event, args) in [
        ("UserPromptSubmit", base_args.as_slice()),
        ("PostModelRequest", [CODEX_DETAIL].as_slice()),
    ] {
        let line = config["hooks"][event][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        let mut cmd = Command::new(system.join("cmd.exe"));
        cmd.args(["/d", "/s", "/c"]).raw_arg(format!("\"{line}\""));
        let mut ps = Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"));
        ps.args(["-NoProfile", "-NonInteractive", "-Command", line]);
        for shell in [&mut cmd, &mut ps] {
            let output = shell
                .current_dir(&f.root)
                .env("PATH", &f.root)
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .unwrap();
            assert!(output.status.success(), "{shell:?}: {output:?}");
            let stdout = String::from_utf8_lossy(&output.stdout);
            for arg in args {
                assert!(
                    stdout.lines().any(|s| s.ends_with(arg)),
                    "{shell:?}: {output:?}"
                );
            }
        }
    }
}

#[test]
fn codex_details_preserve_existing_commands_and_user_settings() {
    let f = Fixture::new();
    let path = executable("codex", &f.exe).unwrap();
    let hooks = events("codex")
        .iter()
        .map(|(name, state)| format!("  \"{name}\" : [ {} ]", entry("codex", &path, state)))
        .collect::<Vec<_>>()
        .join(",\r\n");
    let original = format!("\u{feff}{{ \"custom\":false, \"hooks\":{{\r\n{hooks}\r\n}} }}\r\n");
    f.write(&original);
    assert!(connected("codex", &f.path, &f.exe));
    assert!(!codex_details(&f.path, &f.exe));
    assert_eq!(f.contents(), original);
    change_codex_details(&f.path, &f.exe, true).unwrap();
    assert!(codex_details(&f.path, &f.exe));
    let added = f.contents();
    assert!(added.contains(&hooks));
    assert_eq!(f.backups(), vec![original.as_bytes()]);
    let group = serde_json::from_str::<Value>(added.trim_start_matches('\u{feff}')).unwrap();
    for event in sidestep_core::codex::EVENTS {
        assert_eq!(
            group["hooks"][event][0]["hooks"][0]["command"],
            command("codex", &path, CODEX_DETAIL)
        );
    }
    change_codex_details(&f.path, &f.exe, true).unwrap();
    assert_eq!(f.contents(), added);
    change_codex_details(&f.path, &f.exe, false).unwrap();
    assert!(connected("codex", &f.path, &f.exe));
    assert!(!codex_details(&f.path, &f.exe));
    assert_eq!(f.contents(), original);
}

#[test]
fn hook_executable_names_match_the_distribution() {
    for agent in AGENTS {
        let folder = Path::new(r"C:\Desktop pets");
        assert!(executable(agent, &folder.join("SIDESTEP.EXE")).is_ok());
        assert_eq!(
            executable(agent, &folder.join("Sidestep-Portable-win-x64.EXE")).is_ok(),
            cfg!(feature = "standalone")
        );
        for name in [
            "Sidestep-Portable-win-x64 (1).exe",
            "Other.exe",
            "Sidestep.cmd",
        ] {
            assert!(executable(agent, &folder.join(name)).is_err());
        }
    }
}

#[test]
fn unreadable_hook_ancestor_does_not_expose_the_profile_path() {
    let fixture = Fixture::new();
    let invalid = fixture.root.join("sentinel".repeat(40)).join("hooks.json");
    let error = reject_links(&invalid).unwrap_err();
    assert!(!error.contains("sentinel"));
    assert!(!error.contains(&*fixture.root.to_string_lossy()));
}

#[test]
fn paths_are_pure_and_local() {
    let home = Path::new(r"C:\Synthetic user");
    assert_eq!(
        client_path("codex", home, "").unwrap(),
        home.join(".codex").join("hooks.json")
    );
    assert_eq!(
        client_path("claude", home, "~/custom").unwrap(),
        home.join("custom").join("settings.json")
    );
    assert_eq!(
        client_path("codex", home, "~").unwrap(),
        home.join("hooks.json")
    );
    assert_eq!(
        client_path("claude", home, r"D:\other").unwrap(),
        Path::new(r"D:\other\settings.json")
    );
    assert_eq!(
        client_path("antigravity", home, "").unwrap(),
        home.join(r".gemini\config\hooks.json")
    );
    assert!(client_path("unknown", home, "").is_err());
    for other in [r"\\server\share", r"relative", r"C:\bad:name"] {
        assert!(client_path("codex", home, other).is_err());
    }
}

#[test]
fn new_files_idempotence_mappings_and_recovery() {
    for agent in AGENTS {
        let f = Fixture::new();
        assert!(!connected(agent, &f.path, &f.exe));
        change(agent, &f.path, &f.exe, false).unwrap();
        assert!(!f.path.parent().unwrap().exists());
        change(agent, &f.path, &f.exe, true).unwrap();
        let installed = f.contents();
        mappings(&installed, agent, &f.exe);
        assert!(connected(agent, &f.path, &f.exe));
        assert!(!connected(agent, &f.path, &f.exe.with_extension("old")));
        assert!(f.backups().is_empty());
        change(agent, &f.path, &f.exe, true).unwrap();
        assert_eq!(f.contents(), installed);
        assert!(f.backups().is_empty());
        change(agent, &f.path, &f.exe, false).unwrap();
        assert!(!connected(agent, &f.path, &f.exe));
        assert_eq!(
            serde_json::from_str::<Value>(&f.contents()).unwrap(),
            json!({})
        );
        assert_eq!(f.backups(), vec![installed.into_bytes()]);
        change(agent, &f.path, &f.exe, false).unwrap();
        assert_eq!(f.backups().len(), 1);
    }
}

#[test]
fn existing_settings_round_trip_byte_for_byte() {
    for agent in AGENTS {
        let f = Fixture::new();
        let command = r#"{"type":"command","command":"echo other","timeout":9}"#;
        let other = if agent == "antigravity" {
            command.to_string()
        } else {
            format!(r#"{{"matcher":".*","hooks":[{command}]}}"#)
        };
        let group = if agent == "antigravity" {
            "Sidestep"
        } else {
            r"ho\u006fks"
        };
        let original=format!(
            "\u{feff}{{\r\n\t\"other\"  : [9.8000e-010,12345678901234567890123456789012,true,false,null, \
             \"a\\nb\\tc\\r\\\\d\\/e\\\"f\\b\\f\\u03B2\"],\r\n\t\"{group}\" : {{\r\n\t\t\"Stop\" : [{other}],\
             \r\n\t\t\"Custom\" : [ ]\r\n\t}},\r\n\t\"z\":{{}}\r\n}}\r\n"
        );
        f.write(&original);
        assert!(!connected(agent, &f.path, &f.exe));
        assert_eq!(f.contents(), original);
        change(agent, &f.path, &f.exe, true).unwrap();
        let installed = f.contents();
        assert!(connected(agent, &f.path, &f.exe));
        assert!(installed.starts_with(&original[..original.find("\"Stop\"").unwrap()]));
        assert!(installed.contains(&other) && installed.contains("\"Custom\" : [ ]"));
        assert_eq!(f.backups(), vec![original.as_bytes()]);
        change(agent, &f.path, &f.exe, false).unwrap();
        assert_eq!(f.contents(), original);
        let backups = f.backups();
        assert_eq!(backups.len(), 2);
        assert!(backups.contains(&installed.into_bytes()));
    }
}

#[test]
fn legacy_and_custom_hooks() {
    for agent in ["codex", "claude"] {
        let f = Fixture::new();
        change(agent, &f.path, &f.exe, true).unwrap();
        let legacy = f
            .contents()
            .replace(",\"async\":true", "")
            .replace("interrupted", "idle");
        f.write(&legacy);
        assert!(connected(agent, &f.path, &f.exe));
        change(agent, &f.path, &f.exe, true).unwrap();
        assert_eq!(f.contents(), legacy);
        change(agent, &f.path, &f.exe, false).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&f.contents()).unwrap(),
            json!({})
        );
        for replacement in [
            "\"async\":false,\"timeout\":3",
            "\"async\":\"true\",\"timeout\":3",
            "\"async\":null,\"timeout\":3",
            "\"timeout\":3.0",
            "\"timeout\":3,\"custom\":true",
        ] {
            let custom = legacy.replace("\"timeout\":3", replacement);
            f.write(&custom);
            assert!(!connected(agent, &f.path, &f.exe));
            change(agent, &f.path, &f.exe, false).unwrap();
            assert_eq!(f.contents(), custom);
        }
        let custom = legacy.replace("{\"hooks\":[", "{\"matcher\":\".*\",\"hooks\":[");
        f.write(&custom);
        assert!(!connected(agent, &f.path, &f.exe));
        change(agent, &f.path, &f.exe, false).unwrap();
        assert_eq!(f.contents(), custom);
    }
}

#[test]
fn codex_old_quoted_commands_can_be_removed_or_upgraded_explicitly() {
    let f = Fixture::new();
    let path = f.exe.to_str().unwrap().replace('\\', "/");
    let mut old = json!({"hooks": {}});
    for &(event, state) in events("codex") {
        let state = if state == "interrupted" {
            "idle"
        } else {
            state
        };
        old["hooks"][event] = json!([{"hooks": [{
            "type":"command", "command":format!("\"{path}\" --signal codex {state}"),
            "timeout":3, "async":true
        }]}]);
    }
    let original = old.to_string();
    f.write(&original);
    assert!(connected("codex", &f.path, &f.exe));
    assert_eq!(f.contents(), original);
    assert!(f.backups().is_empty());
    change("codex", &f.path, &f.exe, false).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&f.contents()).unwrap(),
        json!({})
    );
    assert_eq!(f.backups(), vec![original.as_bytes()]);

    // A partial connection may contain old and current handlers for one
    // event, unrelated commands in the same group, or a custom matcher.
    let current: Value = serde_json::from_str(&entry("codex", &path, "working")).unwrap();
    let custom = json!({"type":"command", "command":"echo other", "timeout":9});
    let mut matcher = old["hooks"]["Stop"][0].clone();
    matcher["matcher"] = json!(".*");
    // Even a shell-compatible command needs upgrading if Stop is async.
    let mut async_stop: Value = serde_json::from_str(&entry("codex", &path, "done")).unwrap();
    async_stop["hooks"][0]["async"] = json!(true);
    old["hooks"]["Stop"]
        .as_array_mut()
        .unwrap()
        .push(async_stop);
    old["hooks"]["UserPromptSubmit"]
        .as_array_mut()
        .unwrap()
        .push(current.clone());
    old["hooks"]["Stop"][0]["hooks"]
        .as_array_mut()
        .unwrap()
        .push(custom.clone());
    old["hooks"]["Stop"]
        .as_array_mut()
        .unwrap()
        .push(matcher.clone());
    old["hooks"]
        .as_object_mut()
        .unwrap()
        .remove("PermissionRequest");
    let partial = old.to_string();
    f.write(&partial);
    assert!(!connected("codex", &f.path, &f.exe));
    assert_eq!(f.contents(), partial);
    change("codex", &f.path, &f.exe, true).unwrap();
    assert!(f.backups().contains(&partial.into_bytes()));
    let installed = f.contents();
    let mut config: Value = serde_json::from_str(&installed).unwrap();
    assert_eq!(config["hooks"]["UserPromptSubmit"], json!([current]));
    let stop = config["hooks"]["Stop"].as_array_mut().unwrap();
    assert_eq!(stop.remove(0), json!({"hooks": [custom]}));
    assert_eq!(stop.remove(0), matcher);
    mappings(&config.to_string(), "codex", &f.exe);
    change("codex", &f.path, &f.exe, true).unwrap();
    assert_eq!(f.contents(), installed);
    assert_eq!(f.backups().len(), 2);
}

#[test]
fn other_commands_other_installs_and_external_changes_survive() {
    let f = Fixture::new();
    f.write(r#"{"unrelated":true}"#);
    change("claude", &f.path, &f.exe, true).unwrap();
    let updated = f
        .contents()
        .replace("\"unrelated\":true", "\"unrelated\":false")
        .replace(
            "\"Stop\": [{\"hooks\":[",
            "\"Stop\": [{\"hooks\":[{\"type\":\"command\",\"command\":\"echo other\"},",
        );
    f.write(&updated);
    assert!(connected("claude", &f.path, &f.exe));
    change("claude", &f.path, &f.exe, false).unwrap();
    let value: Value = serde_json::from_str(&f.contents()).unwrap();
    assert_eq!(value["unrelated"], false);
    assert_eq!(
        value["hooks"]["Stop"][0]["hooks"],
        json!([{"type":"command","command":"echo other"}])
    );
    assert!(!f.contents().contains("--signal"));

    let f = Fixture::new();
    let other = f.root.join("other").join("Sidestep.exe");
    change("codex", &f.path, &f.exe, true).unwrap();
    change("codex", &f.path, &other, true).unwrap();
    change("codex", &f.path, &f.exe, false).unwrap();
    assert!(!connected("codex", &f.path, &f.exe));
    assert!(connected("codex", &f.path, &other));
    mappings(&f.contents(), "codex", &other);
}

#[test]
fn blank_unsupported_or_locked_files() {
    for blank in ["", " \r\n\t ", "\u{feff}"] {
        let f = Fixture::new();
        f.write(blank);
        assert!(!connected("codex", &f.path, &f.exe));
        change("codex", &f.path, &f.exe, false).unwrap();
        assert!(f.backups().is_empty());
        change("codex", &f.path, &f.exe, true).unwrap();
        assert_eq!(f.backups(), vec![blank.as_bytes()]);
        mappings(&f.contents(), "codex", &f.exe);
    }
    let f = Fixture::new();
    let mut invalid: Vec<Vec<u8>> = [
        "[1,2]",
        "null",
        "{",
        "{bad}",
        "{ /* keep */ }",
        r#"{"x":1,}"#,
        r#"{"x":01}"#,
        r#"{"x":1e}"#,
        r#"{"x":"\u0Z00"}"#,
        r#"{"x":"\q"}"#,
        r#"{"hooks":{},"ho\u006fks":{}}"#,
        r#"{"hooks":[]}"#,
        r#"{"hooks":{"Stop":{}}}"#,
        r#"{"hooks":{"Stop":[{}]}}"#,
        r#"{"hooks":{"Stop":[{"hooks":[false]}]}}"#,
        r#"{"hooks":{"Stop":[{"hooks":"oops"}]}}"#,
        r#"{"k":"unterminated}"#,
        "{}{}",
    ]
    .into_iter()
    .map(|s| s.as_bytes().to_vec())
    .collect();
    invalid.push(vec![0xc3, 0x28]);
    invalid.push(vec![0; LIMIT + 1]);
    invalid.push(format!("{{\"x\":{}{}}}", "[".repeat(70), "]".repeat(70)).into_bytes());
    for bytes in invalid {
        f.write(&bytes);
        assert!(!connected("codex", &f.path, &f.exe));
        assert!(change("codex", &f.path, &f.exe, true).is_err());
        assert!(change("codex", &f.path, &f.exe, false).is_err());
        assert_eq!(fs::read(&f.path).unwrap(), bytes);
        assert!(f.backups().is_empty());
    }
    f.write("{}");
    let lock = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&f.path)
        .unwrap();
    assert!(!connected("codex", &f.path, &f.exe));
    assert!(change("codex", &f.path, &f.exe, true).is_err());
    drop(lock);
    assert_eq!(f.contents(), "{}");
}

#[test]
fn quoted_paths_and_parallel_calls() {
    let f = Fixture::new();
    for quote in ['\u{201c}', '\u{201d}', '\u{201e}'] {
        let candidate = f.root.join(format!("pet{quote}name")).join("Sidestep.exe");
        assert!(change("codex", &f.path, &candidate, true).is_err());
    }
    for component in ["%HOME%", "$HOME", "my!name", "my\x60name"] {
        let candidate = f.root.join(component).join(f.exe.file_name().unwrap());
        for agent in ["codex", "antigravity"] {
            assert!(change(agent, &f.path, &candidate, true).is_err());
        }
    }
    for candidate in [
        Path::new("Sidestep.exe"),
        Path::new("C:\\tmp\\Sidestep.exe\n"),
    ] {
        assert!(change("claude", &f.path, candidate, true).is_err());
    }
    for name in ["settings.json:stream", "settings.txt"] {
        assert!(change("codex", &f.root.join(name), &f.exe, true).is_err());
    }
    assert!(!f.path.exists());
    let literal = f.root.join("$HOME %test% !greeting!").join("Sidestep.exe");
    change("claude", &f.path, &literal, true).unwrap();
    mappings(&f.contents(), "claude", &literal);

    let f = Fixture::new();
    f.write(r#"{"editor":"default"}"#);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| change("codex", &f.path, &f.exe, true).unwrap());
        }
    });
    assert_eq!(f.backups().len(), 1);
    mappings(&f.contents(), "codex", &f.exe);
}

#[test]
fn race_guard_rejects_replaced_inputs_and_keeps_concurrent_file() {
    let f = Fixture::new();
    let current = b"{\"other\":1}";
    f.write(current);
    assert!(replace(&f.path, Some(b"{\"other\":2}"), b"{}").is_err());
    assert!(replace(&f.path, None, b"{}").is_err());
    assert_eq!(fs::read(&f.path).unwrap(), current);
    assert!(f.backups().is_empty());
}
