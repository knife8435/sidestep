//! Embedded flat string catalogs with English and regional fallback.
use std::{cell::Cell, collections::BTreeMap, sync::LazyLock};

type Catalog = BTreeMap<String, String>;

#[derive(serde::Deserialize)]
struct Locale {
    name: String,
    strings: Catalog,
}

const EMBEDDED: &[(&str, &str)] = &include!(concat!(env!("OUT_DIR"), "/locales.rs"));

fn load(json: &str) -> Option<Locale> {
    let locale: Locale = serde_json::from_str(json).ok()?;
    (!locale.name.trim().is_empty()).then_some(locale)
}

static LOCALES: LazyLock<Vec<(&str, Locale)>> = LazyLock::new(|| {
    EMBEDDED
        .iter()
        .filter_map(|&(id, json)| Some((id, load(json)?)))
        .collect()
});
thread_local! {
    static ACTIVE: Cell<&'static str> = const { Cell::new("en") };
}

fn catalog(id: &str) -> Option<&'static Locale> {
    LOCALES
        .iter()
        .find(|(code, _)| code.eq_ignore_ascii_case(id))
        .map(|(_, l)| l)
}

fn resolved(id: &str) -> &'static str {
    let mut part = id;
    loop {
        if let Some((code, _)) = LOCALES.iter().find(|(code, _)| {
            code.len() == part.len()
                && code
                    .split(['-', '_'])
                    .zip(part.split(['-', '_']))
                    .all(|(a, b)| a.eq_ignore_ascii_case(b))
        }) {
            return code;
        }
        match part.rsplit_once(['-', '_']) {
            Some((prefix, _)) => part = prefix,
            None => return "en",
        }
    }
}

pub fn set_language(preference: &str, system: &str) {
    ACTIVE.set(resolved(if preference.eq_ignore_ascii_case("System") {
        system
    } else {
        preference
    }));
}

/// Use the same locale for the selector as the renderer, including aliases
/// and preferences restored from a build with additional locales.
pub fn selected_id(preference: &str) -> &'static str {
    if preference.eq_ignore_ascii_case("System") || preference.is_empty() {
        "System"
    } else {
        resolved(preference)
    }
}

pub fn languages() -> impl Iterator<Item = (&'static str, &'static str)> {
    [("System", tr("System"))].into_iter().chain(
        LOCALES
            .iter()
            .map(|(id, locale)| (*id, locale.name.as_str())),
    )
}

pub fn lookup<'a>(id: &str, key: &'a str) -> &'a str {
    catalog(resolved(id))
        .and_then(|l| l.strings.get(key))
        .filter(|s| !s.trim().is_empty())
        .or_else(|| catalog("en").and_then(|l| l.strings.get(key)))
        .map_or(key, String::as_str)
}

pub fn tr(key: &str) -> &str {
    ACTIVE.with(|locale| lookup(locale.get(), key))
}

/// Interpolate after translation. Argument strings are never looked up.
pub fn format(key: &str, args: &[(&str, &str)]) -> String {
    let mut result = String::new();
    let mut rest = tr(key);
    while let Some((before, after)) = rest.split_once('{') {
        result.push_str(before);
        if let Some((name, tail)) = after.split_once('}') {
            if let Some((_, value)) = args.iter().find(|(argument, _)| *argument == name) {
                result.push_str(value);
            } else {
                result.push('{');
                result.push_str(name);
                result.push('}');
            }
            rest = tail;
        } else {
            result.push('{');
            rest = after;
            break;
        }
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_selection_and_english_fallback() {
        assert_eq!(languages().next(), Some(("System", "System")));
        assert!(languages().any(|entry| entry == ("en", "English")));
        assert_eq!(resolved("EN-us"), "en");
        assert_eq!(selected_id("EN_us"), "en");
        assert_eq!(selected_id("missing-locale"), "en");
        assert_eq!(selected_id("system"), "System");
        assert_eq!(lookup("missing-locale", "Open settings"), "Open settings");
        assert_eq!(lookup("en", "missing key"), "missing key");
        assert_eq!(
            format("Range {from}–{to}", &[("from", "{to}"), ("to", "3")]),
            "Range {to}–3"
        );
    }

    #[test]
    fn optional_catalogs_degrade_gracefully_and_shipped_catalogs_parse() {
        assert!(load("{").is_none());
        assert!(load(r#"{"name":"   ","strings":{}}"#).is_none());
        assert!(load(r#"{"name":"Test","strings":{"key":[]}}"#).is_none());
        assert_eq!(EMBEDDED.len(), LOCALES.len(), "malformed locale");
        let english = catalog("en").unwrap();
        for (key, text) in &english.strings {
            assert!(!key.trim().is_empty() && !text.trim().is_empty(), "{key:?}");
        }
    }

    #[test]
    fn canonical_catalog_covers_all_settings_and_status_keys() {
        let english = catalog("en").unwrap();
        for key in [
            "Pet",
            "Behavior",
            "Rules",
            "Harnesses",
            "Accessibility",
            "System",
            "Minimize",
            "Close settings and keep the pet running",
            "Current pet · {name}",
            "Hidden during screenshot",
            "Hidden in fullscreen",
            "Hidden by app rule",
            "Native signal received this run",
            "No native signal this run",
            "State only",
            "Show only the action, without names or custom messages.",
            "Move home",
            "Use arrow keys to move 8 px, Shift + arrow for 1 px. Tab to leave.",
            "Clear on hover",
            "Hide under the pointer when motion is reduced or Dodge cursor is off.",
            "Steady colors",
            "Use the idle frame’s colors throughout each animation.",
            "Mute bubbles",
            "Open settings",
            "Quit",
            "Custom",
            "Follow Sprite",
            "Reset to defaults",
            "Live preview",
            "Edit value",
            "Selected",
            "Slider",
            "Bubble duration",
            "Use app rules",
            "Pause app rules without deleting them.",
            "Rules paused. You can still edit this list.",
            "Work timeout",
            "Clear work status after this much inactivity.",
            "Stay visible until work ends or times out.",
            "Dodge pause",
            "Keep your pet still after you summon or drop it.",
            "{milliseconds} ms",
            "{seconds} s",
            "{minutes} min",
            "Show or hide pet",
            "Summon Pip",
        ] {
            assert!(english.strings.contains_key(key), "{key}");
        }
        for duration in crate::config::BubbleDuration::ALL {
            assert!(
                english.strings.contains_key(duration.name()),
                "{duration:?}"
            );
        }
        for &signal in &crate::activity::SIGNALS {
            let action = crate::activity::state(signal).unwrap().action;
            assert!(english.strings.contains_key(action), "{action}");
        }
    }
}
