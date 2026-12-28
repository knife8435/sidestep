//! Shared preferences, validation, migration and atomic storage.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

const LIMIT: usize = 512 * 1024;
pub const PORT: u16 = 47321;
pub const GITHUB_FEED: &str = "https://api.github.com/repos/knife8435/sidestep/releases/latest";
const WORK_MINUTES: [u32; 3] = [5, 15, 30];
const SUMMON_MS: [u32; 3] = [700, 2000, 5000];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Style {
    pub percent: f64,
    pub crisp: bool,
    flip: bool,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            percent: 100.,
            crisp: true,
            flip: false,
        }
    }
}
impl Style {
    pub fn size(&self) -> i32 {
        (self.percent.clamp(50., 250.) * 1.12).round_ties_even() as i32
    }
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Profile {
    pub pet: String,
    pub styles: BTreeMap<String, Style>,
    pub space: i32,
    pub grace_ms: i32,
    pub dodge_speed: i32,
    pub dodge: bool,
    perch_on_window: bool,
    pub dock: i32,
    pub screen: String,
    pub custom_x: f64,
    pub custom_y: f64,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            pet: "pip".into(),
            styles: BTreeMap::new(),
            space: 56,
            grace_ms: 1500,
            dodge_speed: 100,
            dodge: true,
            perch_on_window: false,
            dock: 2,
            screen: String::new(),
            custom_x: 0.88,
            custom_y: 0.88,
        }
    }
}
impl Profile {
    pub fn style(&self, id: &str) -> Style {
        self.styles.get(id).cloned().unwrap_or_else(|| Style {
            crisp: id == "pip",
            ..Default::default()
        })
    }
    pub fn size(&self) -> i32 {
        self.style(&self.pet).size()
    }
    pub fn remember(&mut self) {
        let style = self.style(&self.pet);
        self.styles.entry(self.pet.clone()).or_insert(style);
    }
    pub fn set_size(&mut self, size: i32) {
        let mut style = self.style(&self.pet);
        style.percent = (size.clamp(56, 280) as f64 / 1.12 * 100.).round_ties_even() / 100.;
        self.styles.insert(self.pet.clone(), style);
    }
    fn validate(&mut self) {
        if self.pet.trim().is_empty() {
            self.pet = "pip".into();
        }
        if !(0..=160).contains(&self.space) {
            self.space = 56;
        }
        if !(250..=6000).contains(&self.grace_ms) {
            self.grace_ms = 1500;
        }
        if !(50..=200).contains(&self.dodge_speed) {
            self.dodge_speed = 100;
        }
        if !(0..=3).contains(&self.dock) {
            self.dock = 2;
        }
        if !(0.0..=1.0).contains(&self.custom_x) {
            self.custom_x = 0.88;
        }
        if !(0.0..=1.0).contains(&self.custom_y) {
            self.custom_y = 0.88;
        }
        for s in self.styles.values_mut() {
            s.percent = s.percent.clamp(50., 250.);
        }
    }
}

/// How long a speech bubble can stay visible after a reaction arrives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BubbleDuration {
    #[default]
    Temporary,
    #[serde(rename = "While Active")]
    WhileActive,
    #[serde(rename = "Always Visible")]
    AlwaysVisible,
}

impl BubbleDuration {
    pub const ALL: [Self; 3] = [Self::Temporary, Self::WhileActive, Self::AlwaysVisible];

    pub fn name(self) -> &'static str {
        match self {
            Self::Temporary => "Temporary",
            Self::WhileActive => "While Active",
            Self::AlwaysVisible => "Always Visible",
        }
    }

    pub fn shows_idle(self) -> bool {
        self == Self::AlwaysVisible
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Preferences {
    pub primary: Profile,
    secondary: Profile,
    two_pets: bool,
    pub show_activity: bool,
    pub speech_bubbles: bool,
    pub state_only_captions: bool,
    pub clear_on_hover: bool,
    pub steady_bubble_colors: bool,
    pub bubble_duration: BubbleDuration,
    pub work_timeout_minutes: u32,
    pub auto_hide: bool,
    pub hide_during_capture: bool,
    pub battery_saver: bool,
    /// Foreground names/paths, compared using this desktop's filename rules.
    pub app_hide_rules: Vec<String>,
    pub app_rules_enabled: bool,
    /// System / On / Off accessibility preference.
    pub reduced_motion: String,
    pub pet_opacity: i32,
    /// System / On / Off accessibility preference.
    pub high_contrast: String,
    pub toggle_hotkey: String,
    pub summon_hotkey: String,
    pub summon_pause_ms: u32,
    sound: bool,
    naps: bool,
    pub local_api: bool,
    pub reactions: bool,
    pub local_api_port: u16,
    pub theme: String,
    pub language: String,
    pub custom_colors: crate::colors::CustomColors,
    pub update_url: String,
    pub auto_update: bool,
    pub last_update_check_utc: i64,
    second_source: String,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            primary: Profile::default(),
            secondary: Profile {
                dock: 0,
                ..Default::default()
            },
            two_pets: false,
            show_activity: true,
            speech_bubbles: false,
            state_only_captions: false,
            clear_on_hover: false,
            steady_bubble_colors: false,
            bubble_duration: BubbleDuration::default(),
            work_timeout_minutes: WORK_MINUTES[0],
            auto_hide: true,
            hide_during_capture: true,
            battery_saver: true,
            app_hide_rules: Vec::new(),
            app_rules_enabled: true,
            reduced_motion: "System".into(),
            pet_opacity: 100,
            high_contrast: "System".into(),
            toggle_hotkey: String::new(),
            summon_hotkey: String::new(),
            summon_pause_ms: SUMMON_MS[0],
            sound: false,
            naps: true,
            local_api: false,
            reactions: true,
            local_api_port: PORT,
            theme: "System".into(),
            language: "System".into(),
            custom_colors: crate::colors::CustomColors::default(),
            update_url: GITHUB_FEED.into(),
            auto_update: true,
            last_update_check_utc: 0,
            second_source: "claude".into(),
        }
    }
}

fn normalize_language(value: &str) -> String {
    if value.len() > 64 {
        return "System".into();
    }
    let value = value.trim().replace('_', "-").to_ascii_lowercase();
    if value == "english" {
        return "en".into();
    }
    let mut parts = value.split('-');
    let valid = parts.next().is_some_and(|part| {
        (2..=8).contains(&part.len()) && part.bytes().all(|c| c.is_ascii_lowercase())
    }) && parts.all(|part| {
        (1..=8).contains(&part.len()) && part.bytes().all(|c| c.is_ascii_alphanumeric())
    });
    if valid && value != "system" {
        value
    } else {
        "System".into()
    }
}

fn next_preset(current: u32, choices: [u32; 3]) -> u32 {
    choices
        .windows(2)
        .find(|pair| pair[0] == current)
        .map_or(choices[0], |pair| pair[1])
}

impl Preferences {
    /// Suspending matching must not remove any saved rules.
    pub fn active_rules(&self) -> &[String] {
        if self.app_rules_enabled {
            &self.app_hide_rules
        } else {
            &[]
        }
    }

    pub fn summon_deadline(&self, now: u64) -> u64 {
        now.saturating_add(u64::from(self.summon_pause_ms))
    }

    pub fn cycle_summon_pause(&mut self) {
        self.summon_pause_ms = next_preset(self.summon_pause_ms, SUMMON_MS);
    }

    pub fn cycle_work_timeout(&mut self) {
        self.work_timeout_minutes = next_preset(self.work_timeout_minutes, WORK_MINUTES);
    }

    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let (prefs, damaged) = Self::decode(bytes)?;
        (!damaged).then_some(prefs)
    }

    // A malformed Primary makes the file unsafe to overwrite, but independent
    // settings (especially opt-outs) are still usable during this session.
    fn decode(bytes: &[u8]) -> Option<(Self, bool)> {
        if bytes.len() > LIMIT {
            return None;
        }
        // Windows PowerShell's Out-File and redirection can produce UTF-16.
        // Match File.ReadAllText for profiles edited outside Sidestep.
        let mut raw: Value = match bytes {
            [0xff, 0xfe, body @ ..] | [0xfe, 0xff, body @ ..] => {
                let (words, remainder) = body.as_chunks::<2>();
                if !remainder.is_empty() {
                    return None;
                }
                let read = if bytes[0] == 0xff {
                    u16::from_le_bytes
                } else {
                    u16::from_be_bytes
                };
                let text = char::decode_utf16(words.iter().copied().map(read))
                    .collect::<Result<String, _>>()
                    .ok()?;
                serde_json::from_str(&text).ok()?
            }
            _ => {
                serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).ok()?
            }
        };
        let obj = raw.as_object_mut()?;
        let legacy = !obj.contains_key("Primary");
        let damaged = obj.get("Primary").is_some_and(|v| !v.is_object());
        let size = if legacy {
            obj.get("Size").and_then(Value::as_i64)
        } else {
            None
        };
        if legacy {
            obj.insert("Primary".into(), Value::Object(obj.clone()));
        } else if damaged {
            // Do not let serde interpret an arbitrary array as a positional profile.
            obj.remove("Primary");
        }
        obj.retain(|_, v| !v.is_null());
        if !obj.get("Secondary").is_some_and(Value::is_object) {
            obj.remove("Secondary");
        }
        for key in ["Primary", "Secondary"] {
            if let Some(profile) = obj.get_mut(key).and_then(Value::as_object_mut) {
                // A bad individual setting must not discard an otherwise
                // usable profile or turn an opted-out feature back on.
                profile.retain(|field, v| match field.as_str() {
                    "Pet" | "Screen" => v.is_string(),
                    "Dodge" | "PerchOnWindow" => v.is_boolean(),
                    "Space" | "GraceMs" | "DodgeSpeed" | "Dock" => {
                        v.as_i64().is_some_and(|n| i32::try_from(n).is_ok())
                    }
                    "CustomX" | "CustomY" => v.is_number(),
                    "Styles" => v.is_object(),
                    _ => true,
                });
                if key == "Secondary" {
                    profile.entry("Dock").or_insert(0.into());
                }
                if let Some(styles) = profile.get_mut("Styles").and_then(Value::as_object_mut) {
                    styles.retain(|_, v| {
                        let Some(style) = v.as_object_mut() else {
                            return false;
                        };
                        style.retain(|key, v| match key.as_str() {
                            "Percent" => v.is_number(),
                            "Crisp" | "Flip" => v.is_boolean(),
                            _ => true,
                        });
                        true
                    });
                }
            }
        }
        if !matches!(
            obj.get("LocalApiPort").and_then(Value::as_u64),
            Some(1..=65535)
        ) {
            obj.remove("LocalApiPort");
        }
        for (key, presets) in [
            ("WorkTimeoutMinutes", WORK_MINUTES),
            ("SummonPauseMs", SUMMON_MS),
        ] {
            if !obj
                .get(key)
                .and_then(Value::as_u64)
                .is_some_and(|value| presets.iter().any(|&n| u64::from(n) == value))
            {
                obj.remove(key);
            }
        }
        // A malformed shortcut should disable only that binding, never reset
        // the rest of the profile or prevent a valid second shortcut loading.
        for key in ["ToggleHotkey", "SummonHotkey"] {
            if let Some(value) = obj.get_mut(key) {
                *value = value
                    .as_str()
                    .and_then(crate::hotkeys::normalize)
                    .unwrap_or_default()
                    .into();
            }
        }
        for key in [
            "AutoHide",
            "HideDuringCapture",
            "BatterySaver",
            "AppRulesEnabled",
            "ShowActivity",
            "SpeechBubbles",
            "StateOnlyCaptions",
            "ClearOnHover",
            "SteadyBubbleColors",
            "TwoPets",
            "Sound",
            "Naps",
            "LocalApi",
            "Reactions",
            "AutoUpdate",
        ] {
            if !obj.get(key).is_some_and(Value::is_boolean) {
                obj.remove(key);
            }
        }
        for key in [
            "ReducedMotion",
            "HighContrast",
            "Theme",
            "Language",
            "UpdateUrl",
            "SecondSource",
        ] {
            if !obj.get(key).is_some_and(Value::is_string) {
                obj.remove(key);
            }
        }
        if !obj.get("LastUpdateCheckUtc").is_some_and(Value::is_i64) {
            obj.remove("LastUpdateCheckUtc");
        }
        if let Some(opacity) = obj.get("PetOpacity").and_then(Value::as_i64) {
            obj.insert("PetOpacity".into(), Value::from(opacity.clamp(35, 100)));
        } else {
            obj.remove("PetOpacity");
        }
        if let Some(rules) = obj.get_mut("AppHideRules") {
            if let Some(values) = rules.as_array_mut() {
                // Keep the first spelling for display, and count only unique
                // valid applications toward the cap.
                let mut seen = BTreeSet::new();
                values.retain_mut(|value| {
                    let Value::String(name) = value else {
                        return false;
                    };
                    if seen.len() >= crate::app_rules::MAX_RULES
                        || !crate::app_rules::native_name(name).is_some_and(|key| seen.insert(key))
                    {
                        return false;
                    }
                    if name.trim() != name {
                        *name = name.trim().to_owned();
                    }
                    true
                });
            } else {
                obj.remove("AppHideRules");
            }
        }
        if let Some(duration) = obj.get_mut("BubbleDuration") {
            let canonical = match duration
                .as_str()
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref()
            {
                Some("while active" | "whileactive") => BubbleDuration::WhileActive,
                Some("always visible" | "alwaysvisible") => BubbleDuration::AlwaysVisible,
                _ => BubbleDuration::Temporary,
            };
            *duration = canonical.name().into();
        }
        // An invalid color field should not discard any other preferences.
        if let Some(colors) = obj.get_mut("CustomColors") {
            if let Some(colors) = colors.as_object_mut() {
                colors.retain(|_, v| v.is_string());
            } else {
                obj.remove("CustomColors");
            }
        }
        let mut options: Self = serde_json::from_value(raw).ok()?;
        options.reduced_motion =
            match options.reduced_motion.trim().to_ascii_lowercase().as_str() {
                "on" => "On",
                "off" => "Off",
                _ => "System",
            }
            .into();
        options.high_contrast = match options.high_contrast.trim().to_ascii_lowercase().as_str() {
            "on" => "On",
            "off" => "Off",
            _ => "System",
        }
        .into();
        options.primary.validate();
        options.secondary.validate();
        if let Some(px @ 56..=280) = size {
            options.primary.set_size(px as i32);
        }
        options.theme = match options.theme.trim().to_ascii_lowercase().as_str() {
            "light" => "Light",
            "dark" => "Dark",
            "custom" => "Custom",
            "follow sprite" | "followsprite" => "Follow Sprite",
            _ => "System",
        }
        .into();
        options.language = normalize_language(&options.language);
        options.custom_colors.validate();
        if options.update_url.encode_utf16().count() > 2048 {
            options.update_url.clear();
        }
        options.last_update_check_utc = options.last_update_check_utc.max(0);
        if options.second_source.is_empty() || options.second_source.encode_utf16().count() > 40 {
            options.second_source = "claude".into();
        }
        Some((options, damaged))
    }
    pub fn load(root: &Path) -> Self {
        Save::load(root).0
    }
    pub fn save(&self, root: &Path) -> io::Result<()> {
        self.save_checked(root, false).map(|_| ())
    }
    fn save_checked(&self, root: &Path, protect_existing: bool) -> io::Result<SaveOutcome> {
        let data = serde_json::to_vec(self)?;
        if data.len() > LIMIT {
            return Err(io::Error::other("Preferences exceed 512 KiB."));
        }
        fs::create_dir_all(root)?;
        let dest = root.join("preferences.json");
        if let Some(existing) = read_profile(&dest)? {
            if existing == data {
                return Ok(SaveOutcome::Saved);
            }
            // Unix permits rename over a read-only file in a writable
            // directory. Respect the file permission on every platform.
            if dest.metadata()?.permissions().readonly() {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            if Self::parse(&existing).is_none() {
                preserve_invalid(root, &existing)?;
            } else if protect_existing {
                // The profile was locked or damaged at launch, but has now
                // recovered. Never replace those settings with startup defaults.
                return Ok(SaveOutcome::Recovered);
            }
        }
        // No partial reads. A sharing violation leaves the old profile intact.
        static SERIAL: AtomicU64 = AtomicU64::new(1);
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let staging = root.join(format!("preferences-{}-{serial}.tmp", std::process::id()));
        let mut file = fs::File::create_new(&staging)?;
        let result = file.write_all(&data).and_then(|_| file.sync_all());
        drop(file);
        let result = result.and_then(|_| fs::rename(&staging, &dest));
        if result.is_err() {
            let _ = fs::remove_file(&staging);
        }
        result.map(|_| SaveOutcome::Saved)
    }
}

fn read_profile(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let file = match fs::File::open(path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    let mut bytes = Vec::new();
    file.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        return Err(io::Error::other("Preferences exceed 512 KiB."));
    }
    Ok(Some(bytes))
}

fn preserve_invalid(root: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut index = 0;
    loop {
        let backup = if index == 0 {
            root.join("preferences.json.bak")
        } else {
            root.join(format!("preferences.json.{index}.bak"))
        };
        match fs::File::create_new(&backup) {
            Ok(mut file) => {
                file.write_all(bytes)?;
                return file.sync_all();
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                // A failed rename may be retried. Reuse its completed backup.
                if read_profile(&backup)?.as_deref() == Some(bytes) {
                    return Ok(());
                }
                index += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

enum SaveOutcome {
    Saved,
    Recovered,
}

#[derive(Default)]
pub struct Save {
    pub due: Option<u64>,
    retry: u64,
    protect_existing: bool,
    warning: Option<&'static str>,
}
impl Save {
    pub const RETRY: &'static str =
        "Could not save preferences. Sidestep will retry while it is running.";
    pub const RECOVERED: &'static str =
        "Preferences recovered. Restart Sidestep to load them. Changes in this session cannot be saved.";

    /// Pair the initial settings with their autosave state. A truly missing
    /// file is safe to create. A failed read requires a check before saving.
    pub fn load(root: &Path) -> (Preferences, Self) {
        let (prefs, protect_existing) = match read_profile(&root.join("preferences.json")) {
            Ok(Some(bytes)) => Preferences::decode(&bytes),
            Ok(None) => Some((Preferences::default(), false)),
            Err(_) => None,
        }
        .unwrap_or_else(|| (Preferences::default(), true));
        let save = Self {
            protect_existing,
            ..Self::default()
        };
        (prefs, save)
    }

    pub fn changed(&mut self, now: u64) {
        self.due = Some(now.saturating_add(460));
    }
    pub fn flush(
        &mut self,
        options: &Preferences,
        root: &Path,
        now: u64,
    ) -> Option<(&'static str, bool)> {
        self.due?;
        let message = match options.save_checked(root, self.protect_existing) {
            Ok(SaveOutcome::Saved) => {
                let retrying = self.retry > 0;
                *self = Self::default();
                return retrying.then_some(("Preferences saved.", false));
            }
            Ok(SaveOutcome::Recovered) => Self::RECOVERED,
            Err(_) => Self::RETRY,
        };
        self.retry = (self.retry * 2).clamp(1000, 30000);
        self.due = Some(now.saturating_add(self.retry));
        (self.warning.replace(message) != Some(message)).then_some((message, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_directory;
    #[cfg(windows)]
    use std::os::windows::fs::OpenOptionsExt;

    #[test]
    fn duplicate_rule_aliases_do_not_consume_the_unique_limit() {
        let mut entries = vec!["  /tools/Editor  ".to_string()];
        entries.extend(vec!["Editor".to_owned(); crate::app_rules::MAX_RULES]);
        if cfg!(windows) {
            entries.push(r"C:\Programs\EDITOR.EXE".into());
        }
        if cfg!(target_os = "macos") {
            entries.push("/Applications/EDITOR.app".into());
        }
        entries.extend((1..=70).map(|i| format!("game-{i}")));
        let bytes = serde_json::to_vec(&serde_json::json!({"AppHideRules": entries})).unwrap();
        let rules = Preferences::parse(&bytes).unwrap().app_hide_rules;
        assert_eq!(rules.len(), crate::app_rules::MAX_RULES);
        assert_eq!(rules[0], "/tools/Editor");
        assert_eq!(rules[1], "game-1");
        assert_eq!(rules.last().unwrap(), "game-63");
    }

    #[test]
    fn malformed_primary_preserves_opt_outs_and_original_bytes() {
        for primary in ["false", "42", "null", "[]", r#"["unwanted"]"#] {
            let root = test_directory("bad-primary");
            let bytes = format!(
                r#"{{"Primary":{primary},"Theme":"Dark","AutoUpdate":false,"Reactions":false,"ShowActivity":false}}"#
            );
            fs::write(root.join("preferences.json"), &bytes).unwrap();
            let (mut prefs, mut save) = Save::load(&root);
            assert_eq!(prefs.primary, Profile::default());
            assert!(!prefs.auto_update && !prefs.reactions && !prefs.show_activity);
            assert_eq!(prefs.theme, "Dark");
            prefs.pet_opacity = 80;
            save.changed(0);
            assert_eq!(save.flush(&prefs, &root, 460), None);
            assert_eq!(
                fs::read_to_string(root.join("preferences.json.bak")).unwrap(),
                bytes
            );
            assert_eq!(Preferences::load(&root), prefs);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn damaged_settings_inputs_keep_bounded_values_or_fail_cleanly() {
        let sample = br##"{"Primary":{"CustomX":1e308,"CustomY":-1e308,"Styles":{"pip":{"Percent":1e308}}},"AutoUpdate":false,"Extra":{"ignored":1},"CustomColors":{"Accent":"#zzzXXX"},"PetOpacity":-999}"##;
        for cut in 0..sample.len() {
            assert!(Preferences::parse(&sample[..cut]).is_none());
        }
        for bad in ["NaN", "Infinity", "-Infinity", "1e9999"] {
            let input = format!(r#"{{"Primary":{{"CustomX":{bad}}}}}"#);
            assert!(Preferences::parse(input.as_bytes()).is_none());
        }
        assert!(Preferences::parse(b"[Primary]\nDodge = ").is_none());
        let baseline = Preferences::parse(sample).unwrap();
        assert!(!baseline.auto_update);
        assert_eq!(
            baseline.custom_colors,
            crate::colors::CustomColors::default()
        );
        assert_eq!(baseline.primary.size(), 280);
        assert_eq!(baseline.pet_opacity, 35);

        let mut seed = 0x5eed_u32;
        for _ in 0..1024 {
            let mut bytes = *sample;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            bytes[seed as usize % sample.len()] ^= 1 << (seed >> 29);
            if let Some(prefs) = Preferences::parse(&bytes) {
                assert!((35..=100).contains(&prefs.pet_opacity));
                assert!((56..=280).contains(&prefs.primary.size()));
                assert!((0.0..=1.0).contains(&prefs.primary.custom_x));
                assert!((0.0..=1.0).contains(&prefs.primary.custom_y));
                let saved = serde_json::to_vec(&prefs).unwrap();
                assert_eq!(Preferences::parse(&saved).unwrap(), prefs);
            }
        }
    }

    #[test]
    fn damaged_individual_fields_do_not_reset_a_valid_profile() {
        let prefs = Preferences::parse(
            br#"{
            "Primary": {
                "Pet":"moon","DodgeSpeed":180,"Space":"56","CustomX":false,
                "GraceMs":5000000000,"Styles":{"moon":{"Percent":140,"Flip":3},"bad":7}
            },
            "Secondary": false, "AutoUpdate":false, "LastUpdateCheckUtc":{},
            "AutoHide":false, "LocalApi":"true", "Theme":"Dark", "Language":"en",
            "PetOpacity":500, "Sound":"no", "UpdateUrl":false
        }"#,
        )
        .unwrap();
        assert_eq!(prefs.primary.pet, "moon");
        assert_eq!(prefs.primary.style("moon").percent, 140.);
        assert_eq!(prefs.primary.dodge_speed, 180);
        assert_eq!(prefs.primary.space, 56);
        assert_eq!(prefs.primary.custom_x, 0.88);
        assert_eq!(prefs.primary.grace_ms, 1500);
        assert_eq!(prefs.secondary.dock, 0);
        assert!(!prefs.auto_update && !prefs.auto_hide && !prefs.local_api);
        assert_eq!(prefs.last_update_check_utc, 0);
        assert_eq!(prefs.pet_opacity, 100);
        assert_eq!(prefs.theme, "Dark");
    }

    #[test]
    fn invalid_files_are_preserved_before_the_first_autosave() {
        let root = test_directory("recovery");
        let file = root.join("preferences.json");
        let truncated = br#"{"Theme":"Dark","Primary":{"Pet":"moon""#;
        fs::write(&file, truncated).unwrap();
        let (mut prefs, mut save) = Save::load(&root);
        assert_eq!(prefs, Preferences::default());
        assert_eq!(fs::read(&file).unwrap(), truncated);
        prefs.last_update_check_utc = 100;
        save.changed(0);
        assert_eq!(save.flush(&prefs, &root, 460), None);
        assert_eq!(save.due, None);
        assert_eq!(Preferences::load(&root), prefs);
        assert_eq!(
            fs::read(root.join("preferences.json.bak")).unwrap(),
            truncated
        );
        fs::write(&file, b"{broken").unwrap();
        prefs.save(&root).unwrap();
        assert_eq!(
            fs::read(root.join("preferences.json.bak")).unwrap(),
            truncated
        );
        assert_eq!(
            fs::read(root.join("preferences.json.1.bak")).unwrap(),
            b"{broken"
        );
        fs::write(&file, b"{broken").unwrap();
        prefs.save(&root).unwrap();
        assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn oversized_original_is_untouched_during_bounded_retry() {
        let root = test_directory("oversized");
        let file = root.join("preferences.json");
        let original = vec![b'a'; LIMIT + 1];
        fs::write(&file, &original).unwrap();
        let (prefs, mut save) = Save::load(&root);
        assert_eq!(prefs, Preferences::default());
        save.changed(0);
        let mut now = 460;
        for delay in [1000, 2000, 4000, 8000, 16000, 30000, 30000] {
            let notice = save.flush(&prefs, &root, now);
            assert_eq!(notice, (now == 460).then_some((Save::RETRY, true)));
            now += delay;
            assert_eq!(save.due, Some(now));
        }
        assert_eq!(fs::read(&file).unwrap(), original);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn readonly_files_survive_changes_and_retry_with_the_current_settings() {
        let root = test_directory("readonly");
        let file = root.join("preferences.json");
        let original = br#"{"Primary":{"Pet":"moon"},"Theme":"Dark"}"#;
        fs::write(&file, original).unwrap();
        let permissions = file.metadata().unwrap().permissions();
        let mut readonly = permissions.clone();
        readonly.set_readonly(true);
        fs::set_permissions(&file, readonly).unwrap();
        let (mut prefs, mut save) = Save::load(&root);
        prefs.primary.dodge = false;
        save.changed(10);
        assert!(save.flush(&prefs, &root, 470).unwrap().1);
        assert_eq!(fs::read(&file).unwrap(), original);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(save.due, Some(1470));
        assert_eq!(save.flush(&prefs, &root, 1470), None);
        assert_eq!(save.due, Some(3470));
        fs::set_permissions(&file, permissions).unwrap();
        assert!(!save.flush(&prefs, &root, 3470).unwrap().1);
        assert_eq!(Preferences::load(&root), prefs);
        assert_eq!(save.due, None);
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn unreadable_at_startup_does_not_lose_the_recovered_profile() {
        let root = test_directory("startup-lock");
        let file = root.join("preferences.json");
        let original = br#"{"Primary":{"Pet":"moon"},"Theme":"Dark"}"#;
        fs::write(&file, original).unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&file)
            .unwrap();
        let (mut prefs, mut save) = Save::load(&root);
        assert_eq!(prefs, Preferences::default());
        prefs.last_update_check_utc = 100;
        save.changed(1);
        assert_eq!(save.flush(&prefs, &root, 461), Some((Save::RETRY, true)));
        drop(lock);
        assert_eq!(
            save.flush(&prefs, &root, 1461),
            Some((Save::RECOVERED, true))
        );
        assert_eq!(save.flush(&prefs, &root, 3461), None);
        assert_eq!(fs::read(&file).unwrap(), original);
        assert_eq!(Save::load(&root).0.primary.pet, "moon");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn desktop_defaults_and_invalid_shortcuts() {
        let old = Preferences::parse(br#"{"Theme":"Light"}"#).unwrap();
        assert!(old.auto_hide && old.toggle_hotkey.is_empty() && old.summon_hotkey.is_empty());
        let p = Preferences::parse(br#"{"AutoHide":false,"ToggleHotkey":42,"SummonHotkey":"alt + ctrl + f11","Theme":"Dark"}"#).unwrap();
        assert!(!p.auto_hide && p.toggle_hotkey.is_empty());
        assert_eq!(
            (p.summon_hotkey.as_str(), p.theme.as_str()),
            ("Ctrl+Alt+F11", "Dark")
        );
        let p = Preferences::parse(
            br#"{"AutoHide":"oops","ToggleHotkey":"H","Primary":{"DodgeSpeed":180}}"#,
        )
        .unwrap();
        assert!(p.auto_hide && p.toggle_hotkey.is_empty());
        assert_eq!(p.primary.dodge_speed, 180);
    }
    #[test]
    fn github_default_respects_offline_profiles() {
        let fresh = Preferences::default();
        assert!(fresh.auto_update && !fresh.local_api);
        assert_eq!(fresh.update_url, GITHUB_FEED);
        let disabled = Preferences::parse(br#"{"AutoUpdate":false,"UpdateUrl":""}"#).unwrap();
        assert!(!disabled.auto_update && disabled.update_url.is_empty());
    }

    #[test]
    fn capture_power_and_bubble_preferences_default_and_roundtrip() {
        let old = Preferences::parse(br#"{"Theme":"Light"}"#).unwrap();
        assert!(old.hide_during_capture && old.battery_saver && old.show_activity);
        assert!(!old.speech_bubbles);
        let saved = Preferences::parse(
            br#"{"HideDuringCapture":false,"BatterySaver":false,"ShowActivity":false,"SpeechBubbles":true}"#,
        )
        .unwrap();
        assert!(!saved.hide_during_capture && !saved.battery_saver && !saved.show_activity);
        assert!(saved.speech_bubbles);
        let root = test_directory("desktop-preferences");
        saved.save(&root).unwrap();
        assert_eq!(Preferences::load(&root), saved);
        fs::remove_dir_all(root).unwrap();
        let corrupt = Preferences::parse(
            br#"{"HideDuringCapture":"yes","BatterySaver":null,"SpeechBubbles":5}"#,
        )
        .unwrap();
        assert!(corrupt.hide_during_capture && corrupt.battery_saver);
        assert!(!corrupt.speech_bubbles);
    }

    #[test]
    fn accessibility_and_app_rules_default_clamp_and_roundtrip() {
        let defaults = Preferences::parse(br#"{"Theme":"Dark"}"#).unwrap();
        assert_eq!(defaults.reduced_motion, "System");
        assert_eq!(defaults.high_contrast, "System");
        assert_eq!(defaults.pet_opacity, 100);
        assert!(defaults.app_hide_rules.is_empty());

        let parsed = Preferences::parse(
            br#"{"ReducedMotion":"On","HighContrast":"off","PetOpacity":5,"AppHideRules":["C:\\Tools\\Editor.EXE","","*.exe",17,"media"]}"#,
        )
        .unwrap();
        assert_eq!(parsed.reduced_motion, "On");
        assert_eq!(parsed.high_contrast, "Off");
        assert_eq!(parsed.pet_opacity, 35);
        assert_eq!(parsed.app_hide_rules, [r"C:\Tools\Editor.EXE", "media"]);
        let root = test_directory("accessibility-preferences");
        parsed.save(&root).unwrap();
        assert_eq!(Preferences::load(&root), parsed);
        fs::remove_dir_all(root).unwrap();

        let corrupt = Preferences::parse(
            br#"{"ReducedMotion":42,"HighContrast":true,"PetOpacity":"opaque","AppHideRules":"editor.exe"}"#,
        )
        .unwrap();
        assert_eq!(corrupt.reduced_motion, "System");
        assert_eq!(corrupt.high_contrast, "System");
        assert_eq!(corrupt.pet_opacity, 100);
        assert!(corrupt.app_hide_rules.is_empty());
    }
    #[test]
    fn windows_edited_profiles() {
        let json =
            r#"{"Primary":{"Pet":"旅🦊","DodgeSpeed":143},"Theme":"Dark","AutoUpdate":false}"#;
        let expected = Preferences::parse(json.as_bytes()).unwrap();
        assert_eq!(expected.primary.pet, "旅🦊");
        let utf8 = format!("\u{feff}{json}");
        assert_eq!(Preferences::parse(utf8.as_bytes()).unwrap(), expected);
        for encode in [u16::to_le_bytes, u16::to_be_bytes] {
            let mut bytes: Vec<u8> = utf8.encode_utf16().flat_map(encode).collect();
            assert_eq!(Preferences::parse(&bytes).unwrap(), expected);
            bytes.pop();
            assert!(Preferences::parse(&bytes).is_none());
        }
    }
    #[test]
    fn migration_and_bounds() {
        let p=Preferences::parse(br#"{"Pet":"moon","Size":123,"DodgeSpeed":190,"GraceMs":10,"Dock":3,"CustomX":1.5,"Theme":"dARk","LocalApiPort":90000,"Secondary":{"Dodge":false}}"#).unwrap();
        assert_eq!(p.primary.size(), 123);
        assert_eq!(
            (
                p.primary.dodge_speed,
                p.primary.grace_ms,
                p.primary.custom_x
            ),
            (190, 1500, 0.88)
        );
        assert_eq!(p.theme, "Dark");
        assert_eq!(p.local_api_port, PORT);
        assert_eq!(p.secondary.dock, 0);
        let mut profile = Profile::default();
        for px in 56..=280 {
            profile.set_size(px);
            assert_eq!(profile.size(), px);
        }
        profile.pet = "oth".into();
        assert_eq!(profile.size(), 112);
        assert!(!profile.style("oth").crisp);
        for corrupt in [b"[]".as_slice(), b"null", b"{", b"{\"Primary\":42}", b""] {
            assert!(Preferences::parse(corrupt).is_none());
        }
    }
    #[cfg(windows)]
    #[test]
    fn atomic_roundtrip_and_lock() {
        let root = test_directory("prefs");
        assert_eq!(Preferences::load(&root), Preferences::default());
        let mut p = Preferences {
            local_api: true,
            local_api_port: 48177,
            theme: "Dark".into(),
            auto_update: false,
            update_url: "http://127.0.0.1:47322/manifest.json".into(),
            last_update_check_utc: 1798200000,
            ..Preferences::default()
        };
        p.primary.set_size(157);
        p.primary.dodge_speed = 188;
        p.primary.dock = 3;
        p.primary.screen = "DISPLAY2".into();
        p.save(&root).unwrap();
        assert_eq!(Preferences::load(&root), p);
        let file = root.join("preferences.json");
        let old = fs::read(&file).unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&file)
            .unwrap();
        p.primary.set_size(133);
        let mut save = Save::default();
        save.changed(0);
        assert!(save.flush(&p, &root, 460).unwrap().1);
        assert_eq!(save.due, Some(1460));
        assert_eq!(fs::read(&file).unwrap(), old);
        drop(lock);
        assert!(!save.flush(&p, &root, 1460).unwrap().1);
        assert_eq!(save.due, None);
        assert_eq!(Preferences::load(&root), p);
        fs::write(&file, "broken").unwrap();
        assert_eq!(Preferences::load(&root), Preferences::default());
        fs::write(&file, vec![b' '; LIMIT + 1]).unwrap();
        assert_eq!(Preferences::load(&root), Preferences::default());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn appearance_migration_preserves_legacy_options() {
        let old = Preferences::parse(
            br#"{
            "Primary":{"Pet":"mine/moon.zip","DodgeSpeed":170,"Dock":3},
            "Theme":"Dark","LocalApi":true,"LocalApiPort":48173,"AppHideRules":["editor.exe"]
        }"#,
        )
        .unwrap();
        assert_eq!(old.language, "System");
        assert_eq!(old.theme, "Dark");
        assert_eq!(old.custom_colors, crate::colors::CustomColors::default());
        assert_eq!(old.primary.pet, "mine/moon.zip");
        assert_eq!(old.primary.dodge_speed, 170);
        assert_eq!(old.primary.dock, 3);
        assert!(old.local_api);
        assert_eq!(old.local_api_port, 48173);
        assert_eq!(old.app_hide_rules, ["editor.exe"]);

        let corrupt = Preferences::parse(
            br#"{
            "Language":42,"Theme":"Custom","CustomColors":{"Accent":false,"Text":"<invalid>"},
            "Primary":{"DodgeSpeed":172},"ShowActivity":false
        }"#,
        )
        .unwrap();
        assert_eq!(corrupt.language, "System");
        assert_eq!(corrupt.theme, "Custom");
        assert_eq!(
            corrupt.custom_colors,
            crate::colors::CustomColors::default()
        );
        assert_eq!(corrupt.primary.dodge_speed, 172);
        assert!(!corrupt.show_activity);
    }

    #[test]
    fn appearance_roundtrips_with_region_and_custom_theme() {
        let chosen = Preferences::parse(
            br##"{
            "Language":"pt_BR","Theme":"Follow Sprite","CustomColors":{"Accent":"#123456"}
        }"##,
        )
        .unwrap();
        assert_eq!(chosen.language, "pt-br");
        assert_eq!(chosen.theme, "Follow Sprite");
        assert_ne!(chosen.custom_colors, crate::colors::CustomColors::default());
        let root = test_directory("appearance");
        chosen.save(&root).unwrap();
        assert_eq!(Preferences::load(&root), chosen);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rule_pause_preserves_legacy_rules_across_save_and_resume() {
        let mut prefs = Preferences::parse(br#"{"AppHideRules":["editor","notes"]}"#).unwrap();
        assert_eq!(prefs.active_rules(), ["editor", "notes"]);
        prefs.app_rules_enabled = false;
        let root = test_directory("paused-rules");
        prefs.save(&root).unwrap();
        let mut loaded = Preferences::load(&root);
        assert!(loaded.active_rules().is_empty());
        assert_eq!(loaded.app_hide_rules, ["editor", "notes"]);
        loaded.app_rules_enabled = true;
        assert_eq!(loaded.active_rules(), ["editor", "notes"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn timing_presets_migrate_cycle_and_survive_malformed_neighbors() {
        let mut prefs = Preferences::parse(br#"{"Primary":{"Dodge":false}}"#).unwrap();
        for (minutes, pause) in [(5, 700), (15, 2000), (30, 5000), (5, 700)] {
            assert_eq!(
                (prefs.work_timeout_minutes, prefs.summon_pause_ms),
                (minutes, pause)
            );
            assert_eq!(prefs.summon_deadline(15), 15 + u64::from(pause));
            assert_eq!(prefs.summon_deadline(u64::MAX - 1), u64::MAX);
            let value = serde_json::to_value(&prefs).unwrap();
            assert_eq!(value["WorkTimeoutMinutes"], minutes);
            assert_eq!(value["SummonPauseMs"], pause);
            assert_eq!(value["AppRulesEnabled"], true);
            assert_eq!(
                Preferences::parse(value.to_string().as_bytes()).unwrap(),
                prefs
            );
            prefs.cycle_work_timeout();
            prefs.cycle_summon_pause();
        }
        for invalid in ["-1", "0", "4294967297", "2.5", "null", r#""5""#, "{}", "[]"] {
            let json = format!(
                r#"{{"WorkTimeoutMinutes":{invalid},"SummonPauseMs":{invalid},"AppRulesEnabled":{invalid},"AutoUpdate":false}}"#
            );
            let prefs = Preferences::parse(json.as_bytes()).unwrap();
            assert_eq!(
                (prefs.work_timeout_minutes, prefs.summon_pause_ms),
                (5, 700)
            );
            assert!(prefs.app_rules_enabled && !prefs.auto_update);
        }
    }

    #[test]
    fn migrated_display_flags_survive_bad_neighbors_and_invalid_hex() {
        for primary in [r#""Size":90"#, r#""Primary":{"Dodge":false}"#] {
            for invalid in ["null", "0", "[]", "{}", r#""false""#] {
                let input = format!(
                    r##"{{
                    {primary}, "ShowActivity":false, "StateOnlyCaptions":true,
                    "ClearOnHover":{invalid}, "SteadyBubbleColors":true,
                    "CustomColors":{{"Accent":"#abc","Text":"12345💛",
                                     "Panel":"fF00aa","Background":{invalid}}}
                }}"##
                );
                let prefs = Preferences::parse(input.as_bytes()).unwrap();
                assert!(!prefs.show_activity && !prefs.clear_on_hover);
                assert!(prefs.state_only_captions && prefs.steady_bubble_colors);
                assert_eq!(prefs.bubble_duration, BubbleDuration::Temporary);
                assert_eq!(prefs.custom_colors.accent, "");
                assert_eq!(prefs.custom_colors.text, "");
                assert_eq!(prefs.custom_colors.background, "");
                assert_eq!(prefs.custom_colors.panel, "#FF00AA");
                let saved = serde_json::to_vec(&prefs).unwrap();
                assert_eq!(Preferences::parse(&saved).unwrap(), prefs);
            }
        }
    }

    #[test]
    fn optional_display_flags_recover_independently() {
        for (key, get) in [
            (
                "StateOnlyCaptions",
                (|p: &Preferences| p.state_only_captions) as fn(&Preferences) -> bool,
            ),
            ("ClearOnHover", |p: &Preferences| p.clear_on_hover),
            ("SteadyBubbleColors", |p: &Preferences| {
                p.steady_bubble_colors
            }),
        ] {
            let mut profile = serde_json::json!({"AutoUpdate": false});
            for value in [
                Value::Null,
                true.into(),
                1.into(),
                "yes".into(),
                false.into(),
            ] {
                if value != Value::Null {
                    profile[key] = value.clone();
                }
                let parsed = Preferences::parse(&serde_json::to_vec(&profile).unwrap()).unwrap();
                assert!(!parsed.auto_update);
                assert_eq!(get(&parsed), value == Value::Bool(true), "{key}");
                let saved = serde_json::to_vec(&parsed).unwrap();
                assert_eq!(Preferences::parse(&saved).unwrap(), parsed);
            }
        }
    }

    #[test]
    fn bubble_duration_migrates_persists_and_ignores_unknown_values() {
        let legacy = Preferences::parse(br#"{"SpeechBubbles":true}"#).unwrap();
        assert!(legacy.speech_bubbles);
        assert_eq!(legacy.bubble_duration, BubbleDuration::Temporary);
        for mode in BubbleDuration::ALL {
            let prefs = Preferences {
                bubble_duration: mode,
                ..Preferences::default()
            };
            let json = serde_json::to_vec(&prefs).unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&json).unwrap()["BubbleDuration"],
                mode.name()
            );
            assert_eq!(Preferences::parse(&json).unwrap(), prefs);
        }
        let unknown = Preferences::parse(br#"{"BubbleDuration":"forever","Dodge":false}"#).unwrap();
        assert!(!unknown.primary.dodge);
        assert_eq!(unknown.bubble_duration, BubbleDuration::Temporary);
    }
}
