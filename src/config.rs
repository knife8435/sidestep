//! Preferences and portable data. Keep the original native profile location
//! so an existing library remains accessible after replacing the executable.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const LIMIT: usize = 512 * 1024;
pub const PORT: u16 = 47321;
pub fn portable(exe_dir: &Path) -> bool {
    // Setup installs the same bytes as the portable download. Its marker
    // takes priority, even if a portable marker survived a manual upgrade.
    !exe_dir.join("Sidestep.installed").is_file()
        && (cfg!(feature = "standalone") || exe_dir.join("Sidestep.portable").is_file())
}
pub fn data_root(exe_dir: &Path) -> Result<PathBuf, String> {
    if portable(exe_dir) {
        Ok(exe_dir.join("data"))
    } else {
        env::var_os("LOCALAPPDATA")
            .filter(|d| !d.is_empty())
            .map(|d| PathBuf::from(d).join("Sidestep-Rust"))
            .ok_or_else(|| "Could not locate Local AppData.".into())
    }
}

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

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Preferences {
    pub primary: Profile,
    secondary: Profile,
    two_pets: bool,
    pub show_activity: bool,
    pub speech_bubbles: bool,
    pub auto_hide: bool,
    pub hide_during_capture: bool,
    pub battery_saver: bool,
    /// Executable names/paths to hide for, matched case-insensitively.
    pub app_hide_rules: Vec<String>,
    /// System / On / Off accessibility preference.
    pub reduced_motion: String,
    pub pet_opacity: i32,
    /// System / On / Off accessibility preference.
    pub high_contrast: String,
    pub toggle_hotkey: String,
    pub summon_hotkey: String,
    sound: bool,
    naps: bool,
    pub local_api: bool,
    pub reactions: bool,
    pub local_api_port: u16,
    pub theme: String,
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
            auto_hide: true,
            hide_during_capture: true,
            battery_saver: true,
            app_hide_rules: Vec::new(),
            reduced_motion: "System".into(),
            pet_opacity: 100,
            high_contrast: "System".into(),
            toggle_hotkey: String::new(),
            summon_hotkey: String::new(),
            sound: false,
            naps: true,
            local_api: false,
            reactions: true,
            local_api_port: PORT,
            theme: "System".into(),
            update_url: crate::update::GITHUB_FEED.into(),
            auto_update: true,
            last_update_check_utc: 0,
            second_source: "claude".into(),
        }
    }
}

impl Preferences {
    fn parse(bytes: &[u8]) -> Option<Self> {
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
        let size = if legacy {
            obj.get("Size").and_then(Value::as_i64)
        } else {
            None
        };
        if legacy {
            obj.insert("Primary".into(), Value::Object(obj.clone()));
        }
        obj.retain(|_, v| !v.is_null());
        for key in ["Primary", "Secondary"] {
            if let Some(profile) = obj.get_mut(key).and_then(Value::as_object_mut) {
                profile.retain(|_, v| !v.is_null());
                if key == "Secondary" {
                    profile.entry("Dock").or_insert(0.into());
                }
                if let Some(styles) = profile.get_mut("Styles").and_then(Value::as_object_mut) {
                    styles.retain(|_, v| !v.is_null());
                }
            }
        }
        if !matches!(
            obj.get("LocalApiPort").and_then(Value::as_u64),
            Some(1..=65535)
        ) {
            obj.remove("LocalApiPort");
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
            "ShowActivity",
            "SpeechBubbles",
        ] {
            if !obj.get(key).is_some_and(Value::is_boolean) {
                obj.remove(key);
            }
        }
        for key in ["ReducedMotion", "HighContrast"] {
            if !obj.get(key).is_some_and(Value::is_string) {
                obj.remove(key);
            }
        }
        if let Some(opacity) = obj.get("PetOpacity").and_then(Value::as_i64) {
            obj.insert("PetOpacity".into(), Value::from(opacity.clamp(35, 100)));
        } else {
            obj.remove("PetOpacity");
        }
        if let Some(rules) = obj.get_mut("AppHideRules") {
            if let Some(values) = rules.as_array_mut() {
                values.retain(|value| {
                    value.as_str().is_some_and(|name| {
                        !name.trim().is_empty()
                            && name.encode_utf16().count() <= 32_767
                            && crate::app_rules::normalize_executable(name).is_some()
                    })
                });
                values.truncate(crate::app_rules::MAX_RULES);
            } else {
                obj.remove("AppHideRules");
            }
        }
        let mut options: Self = serde_json::from_value(raw).ok()?;
        options.reduced_motion = match options.reduced_motion.to_ascii_lowercase().as_str() {
            "on" => "On",
            "off" => "Off",
            _ => "System",
        }
        .into();
        options.high_contrast = match options.high_contrast.to_ascii_lowercase().as_str() {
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
        options.theme = match options.theme.to_ascii_lowercase().as_str() {
            "light" => "Light",
            "dark" => "Dark",
            _ => "System",
        }
        .into();
        if options.update_url.encode_utf16().count() > 2048 {
            options.update_url.clear();
        }
        options.last_update_check_utc = options.last_update_check_utc.max(0);
        if options.second_source.is_empty() || options.second_source.encode_utf16().count() > 40 {
            options.second_source = "claude".into();
        }
        Some(options)
    }
    pub fn load(root: &Path) -> Self {
        let mut bytes = Vec::new();
        fs::File::open(root.join("preferences.json"))
            .and_then(|f| f.take((LIMIT + 1) as u64).read_to_end(&mut bytes))
            .ok()
            .and_then(|_| Self::parse(&bytes))
            .unwrap_or_default()
    }
    pub fn save(&self, root: &Path) -> io::Result<()> {
        let data = serde_json::to_vec(self)?;
        if data.len() > LIMIT {
            return Err(io::Error::other("Preferences exceed 512 KiB."));
        }
        fs::create_dir_all(root)?;
        let dest = root.join("preferences.json");
        if dest.metadata().is_ok_and(|m| m.len() == data.len() as u64)
            && fs::read(&dest).is_ok_and(|existing| data == existing)
        {
            return Ok(());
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
        result
    }
}

#[derive(Default)]
pub struct Save {
    pub due: Option<u64>,
    retry: u64,
}
impl Save {
    pub fn changed(&mut self, now: u64) {
        self.due = Some(now + 460);
    }
    pub fn flush(
        &mut self,
        options: &Preferences,
        root: &Path,
        now: u64,
    ) -> Option<(&'static str, bool)> {
        self.due?;
        let retrying = self.retry > 0;
        if options.save(root).is_ok() {
            self.due = None;
            self.retry = 0;
            retrying.then_some(("Preferences saved.", false))
        } else {
            self.retry = (self.retry * 2).clamp(1000, 30000);
            self.due = Some(now + self.retry);
            (!retrying).then_some((
                "Could not save preferences. Sidestep will retry while it is running.",
                true,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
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
    fn standalone_uses_local_data_without_marker() {
        let dir = crate::test_directory("portable");
        let local = dir.join("data");
        if cfg!(feature = "standalone") {
            assert_eq!(data_root(&dir).unwrap(), local);
        } else if let Some(base) = env::var_os("LOCALAPPDATA").filter(|s| !s.is_empty()) {
            assert_eq!(
                data_root(&dir).unwrap(),
                PathBuf::from(base).join("Sidestep-Rust")
            );
        } else {
            assert!(data_root(&dir).is_err());
        }
        fs::write(dir.join("Sidestep.portable"), "").unwrap();
        assert_eq!(data_root(&dir).unwrap(), local);
        assert!(!local.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn setup_marker_selects_appdata_for_the_same_executable() {
        let dir = crate::test_directory("installed");
        let installed = dir.join("Sidestep.installed");
        fs::write(&installed, b"Sidestep installed").unwrap();
        let expected = env::var_os("LOCALAPPDATA")
            .filter(|d| !d.is_empty())
            .map(|base| PathBuf::from(base).join("Sidestep-Rust"));
        assert_eq!(data_root(&dir).ok(), expected);
        fs::write(dir.join("Sidestep.portable"), "").unwrap();
        assert_eq!(data_root(&dir).ok(), expected);
        fs::remove_file(installed).unwrap();
        assert_eq!(data_root(&dir).unwrap(), dir.join("data"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn github_default_respects_offline_profiles() {
        let fresh = Preferences::default();
        assert!(fresh.auto_update && !fresh.local_api);
        assert_eq!(fresh.update_url, crate::update::GITHUB_FEED);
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
        let root = crate::test_directory("desktop-preferences");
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
        let root = crate::test_directory("accessibility-preferences");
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
    #[test]
    fn atomic_roundtrip_and_lock() {
        let dir = crate::test_directory("prefs");
        fs::write(dir.join("Sidestep.portable"), "").unwrap();
        let root = data_root(&dir).unwrap();
        assert_eq!(root, dir.join("data"));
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
        fs::remove_dir_all(dir).unwrap();
    }
}
