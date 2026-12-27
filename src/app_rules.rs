//! Pure matching and visibility helpers for foreground-application rules.
//!
//! Rules are temporary hide suppressors. They never mutate the user's manual
//! visibility preference, so leaving a matched application cannot undo Hide.

pub(crate) const MAX_RULES: usize = 64;

/// Normalize an executable name or path to a case-insensitive image stem.
///
/// Both `editor` and `C:\\Tools\\Editor.EXE` normalize to `editor`. Empty,
/// malformed, wildcard, and non-executable path tails are rejected so an
/// invalid rule cannot accidentally match every foreground window.
pub(crate) fn normalize_executable(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value.encode_utf16().count() > 32_767 {
        return None;
    }

    let leaf = value.rsplit(['\\', '/']).next()?;
    if leaf.is_empty() || leaf == "." || leaf == ".." {
        return None;
    }

    // Reject characters that are not valid in a Windows filename component,
    // especially wildcards which would otherwise turn exact matching fuzzy.
    if leaf
        .chars()
        .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return None;
    }

    let stem = match leaf.rsplit_once('.') {
        Some((stem, extension)) if extension.eq_ignore_ascii_case("exe") => stem,
        _ => leaf,
    };
    if stem.is_empty() || stem.trim() != stem || stem.ends_with('.') {
        return None;
    }
    Some(stem.to_lowercase())
}

/// Returns true when the known foreground executable matches any hide rule.
///
/// Unknown foreground names and malformed/empty rules fail open. This keeps
/// inaccessible windows and stale configuration from hiding the pet broadly.
pub(crate) fn hides_foreground(foreground: Option<&str>, rules: &[String]) -> bool {
    let Some(foreground) = foreground.and_then(normalize_executable) else {
        return false;
    };
    rules
        .iter()
        .filter_map(|rule| normalize_executable(rule))
        .any(|rule| rule == foreground)
}

/// Resolve overlay visibility without allowing an application rule to show a
/// pet the user manually hid. Other temporary suppressors remain authoritative.
pub(crate) fn resolve_visibility(
    manually_visible: bool,
    fullscreen: bool,
    capturing: bool,
    app_rule_hides: bool,
) -> bool {
    manually_visible && !fullscreen && !capturing && !app_rule_hides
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
    fn manual_hide_and_temporary_suppressors_keep_visibility_priority() {
        assert!(resolve_visibility(true, false, false, false));
        assert!(!resolve_visibility(false, false, false, false));
        assert!(!resolve_visibility(true, true, false, false));
        assert!(!resolve_visibility(true, false, true, false));
        assert!(!resolve_visibility(true, false, false, true));
        // No temporary state, including an app rule, can restore a manual hide.
        assert!(!resolve_visibility(false, false, false, true));
        assert!(!resolve_visibility(false, true, true, true));
    }
}
