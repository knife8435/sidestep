//! Pure matching for foreground-application rules.
//!
//! Rules are temporary hide suppressors. They never mutate the user's manual
//! visibility preference, so leaving a matched application cannot undo Hide.

pub const MAX_RULES: usize = 64;

/// Windows rules may retain legacy paths on disk. Only the filename is
/// needed for matching, Settings and accessibility announcements.
pub fn executable_leaf(value: &str) -> &str {
    value.rsplit(['\\', '/']).next().unwrap_or_default()
}

/// Normalize an executable name or path to a case-insensitive image stem.
///
/// Both `editor` and `C:\\Tools\\Editor.EXE` normalize to `editor`. Empty,
/// malformed, wildcard, and non-executable path tails are rejected so an
/// invalid rule cannot accidentally match every foreground window.
pub fn normalize_executable(value: &str) -> Option<String> {
    normalize_for(value, Target::Windows)
}

/// Returns true when the known foreground executable matches any hide rule.
///
/// Unknown foreground names and malformed/empty rules fail open. This keeps
/// inaccessible windows and stale configuration from hiding the pet broadly.
pub fn hides_foreground(foreground: Option<&str>, rules: &[String]) -> bool {
    matches_rule(foreground, rules, Target::Windows)
}

#[derive(Clone, Copy)]
enum Target {
    Windows,
    MacOS,
    Linux,
}

const HOST: Target = if cfg!(target_os = "macos") {
    Target::MacOS
} else if cfg!(target_os = "linux") {
    Target::Linux
} else {
    Target::Windows
};

fn normalize_for(value: &str, target: Target) -> Option<String> {
    let value = value.trim();
    if value.encode_utf16().count() > 32_767 || value.chars().any(char::is_control) {
        return None;
    }
    // Check the entire rule before discarding directories. A wildcard in a
    // directory must not become a broad filename-only hide rule.
    let path = match target {
        Target::Windows => value.strip_prefix(r"\\?\").unwrap_or(value),
        Target::MacOS | Target::Linux => value,
    };
    if path.contains(['?', '*']) {
        return None;
    }
    let leaf = match target {
        Target::Windows => executable_leaf(path),
        Target::MacOS | Target::Linux => path.rsplit('/').next()?,
    };
    if matches!(leaf, "" | "." | "..") {
        return None;
    }
    let suffix = match target {
        Target::Windows if leaf.contains(['<', '>', ':', '"', '|']) => return None,
        Target::Windows => "exe",
        Target::MacOS => "app",
        Target::Linux => return Some(leaf.to_owned()),
    };
    let stem = match leaf.rsplit_once('.') {
        Some((stem, extension)) if extension.eq_ignore_ascii_case(suffix) => stem,
        _ => leaf,
    };
    if stem.is_empty() || stem.trim() != stem || stem.ends_with('.') {
        return None;
    }
    Some(stem.to_lowercase())
}

pub(crate) fn native_name(value: &str) -> Option<String> {
    normalize_for(value, HOST)
}

pub fn hides_native_foreground(foreground: Option<&str>, rules: &[String]) -> bool {
    matches_rule(foreground, rules, HOST)
}

fn matches_rule(foreground: Option<&str>, rules: &[String], target: Target) -> bool {
    let Some(foreground) = foreground.and_then(|name| normalize_for(name, target)) else {
        return false;
    };
    rules
        .iter()
        .filter_map(|rule| normalize_for(rule, target))
        .any(|rule| rule == foreground)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executable_paths_and_names_match_without_case_or_exe_suffix() {
        assert_eq!(normalize_executable("Editor"), Some("editor".into()));
        assert_eq!(
            normalize_executable(r"C:\Tools\EDITOR.EXE"),
            Some("editor".into())
        );
        assert_eq!(
            normalize_executable("player.com"),
            Some("player.com".into())
        );

        let rules = vec!["C:/Apps/Editor.exe".into()];
        assert!(hides_foreground(Some("EDITOR.EXE"), &rules));
        assert!(hides_foreground(Some(r"D:\Portable\editor.exe"), &rules));
        assert!(!hides_foreground(Some("editor-beta.exe"), &rules));
    }

    #[test]
    fn invalid_empty_or_unknown_names_fail_open() {
        for value in ["", "  ", "..", "folder\\", "*.exe", "a?.exe", "foo:bar.exe"] {
            assert_eq!(normalize_executable(value), None, "{value:?}");
        }
        assert!(!hides_foreground(None, &["editor".into()]));
        assert!(!hides_foreground(Some(""), &["editor".into()]));
        assert!(!hides_foreground(
            Some("editor.exe"),
            &[String::new(), "*.exe".into(), "   ".into()]
        ));
    }

    #[test]
    fn invalid_path_prefixes_never_turn_into_filename_rules() {
        for target in [Target::Windows, Target::MacOS, Target::Linux] {
            for path in ["*/editor", "/apps/test?/editor", "bad\npath/editor"] {
                assert!(!matches_rule(Some("editor"), &[path.into()], target));
            }
        }
        assert_eq!(
            normalize_executable(r"\\?\C:\Apps\Editor.exe").as_deref(),
            Some("editor")
        );
    }

    #[test]
    fn native_names_observe_platform_suffix_and_case_rules() {
        for (target, path, expected) in [
            (Target::Windows, r"  C:\Apps\Editor.EXE  ", "editor"),
            (Target::MacOS, "/Applications/My Editor.app", "my editor"),
            (
                Target::MacOS,
                "/Applications/My Editor.app/Contents/MacOS/My Editor",
                "my editor",
            ),
            (Target::MacOS, "com.Example.Editor", "com.example.editor"),
            (Target::Linux, "  /usr/local/bin/MyEditor  ", "MyEditor"),
            (Target::Linux, "/usr/local/bin/editor.exe", "editor.exe"),
            (Target::Linux, ".hidden-bin", ".hidden-bin"),
        ] {
            assert_eq!(
                normalize_for(path, target).as_deref(),
                Some(expected),
                "{path}"
            );
        }
        for target in [Target::Windows, Target::MacOS, Target::Linux] {
            for invalid in [
                "",
                "   ",
                ".",
                "..",
                "/usr/bin/",
                "*.exe",
                "??",
                "a\0b",
                "bad\0path/editor",
            ] {
                assert_eq!(normalize_for(invalid, target), None, "{invalid:?}");
            }
        }
        let rules = ["Editor".into()];
        assert!(hides_native_foreground(Some("/usr/bin/Editor"), &rules));
        assert_eq!(
            hides_native_foreground(Some("editor"), &rules),
            !cfg!(target_os = "linux")
        );
        assert_eq!(
            hides_native_foreground(Some("Editor.exe"), &rules),
            cfg!(windows)
        );
        assert_eq!(
            hides_native_foreground(Some("Editor.app"), &rules),
            cfg!(target_os = "macos")
        );
    }
}
