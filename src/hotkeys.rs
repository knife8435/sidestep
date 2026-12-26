//! Global shortcuts belong to the UI thread and its message-only window.
use windows_sys::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

const INVALID: &str = "Use Ctrl or Alt with A–Z, 0–9 or F1–F11.";
const BUSY: &str = "Shortcut unavailable. Choose another combination.";

#[derive(Clone, Copy, PartialEq, Eq)]
struct Chord {
    vk: u32,
    mods: u32,
}

impl Chord {
    fn new(vk: u32, mods: u32) -> Option<Self> {
        if mods & (MOD_CONTROL | MOD_ALT) == 0
            || mods & !(MOD_CONTROL | MOD_ALT | MOD_SHIFT) != 0
            || (mods == MOD_ALT && vk == VK_F4 as u32)
            || !(matches!(vk, 0x30..=0x39 | 0x41..=0x5a)
                || (VK_F1 as u32..=VK_F11 as u32).contains(&vk))
        {
            return None;
        }
        Some(Self { vk, mods })
    }

    fn parse(text: &str) -> Option<Self> {
        let (prefix, key) = text.rsplit_once('+')?;
        let mut mods = 0;
        for name in prefix.split('+') {
            let flag = match name.trim().to_ascii_lowercase().as_str() {
                "ctrl" => MOD_CONTROL,
                "alt" => MOD_ALT,
                "shift" => MOD_SHIFT,
                _ => return None,
            };
            if mods & flag != 0 {
                return None;
            }
            mods |= flag;
        }
        let key = key.trim().to_ascii_uppercase();
        let vk = match key.as_bytes() {
            [c] if c.is_ascii_alphanumeric() => *c as u32,
            [b'F', b'1'..=b'9'] | [b'F', b'1', b'0'..=b'1'] => {
                VK_F1 as u32 + key[1..].parse::<u32>().ok()? - 1
            }
            _ => return None,
        };
        Self::new(vk, mods)
    }

    fn label(self) -> String {
        let mut name = String::new();
        for (flag, prefix) in [
            (MOD_CONTROL, "Ctrl+"),
            (MOD_ALT, "Alt+"),
            (MOD_SHIFT, "Shift+"),
        ] {
            if self.mods & flag != 0 {
                name.push_str(prefix);
            }
        }
        if self.vk >= VK_F1 as u32 {
            name.push_str(&format!("F{}", self.vk - VK_F1 as u32 + 1));
        } else {
            name.push(self.vk as u8 as char);
        }
        name
    }

    fn message(self) -> u32 {
        (self.vk << 16) | self.mods
    }
}

pub fn binding(vk: u32, modifiers: u32) -> Option<String> {
    Chord::new(vk, modifiers).map(Chord::label)
}

pub fn normalize(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        Some(String::new())
    } else {
        Chord::parse(text).map(Chord::label)
    }
}

pub struct Hotkeys {
    #[cfg(not(test))]
    hwnd: HWND,
    #[cfg(test)]
    registry: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<i32, Chord>>>,
    slots: [Option<(i32, Chord)>; 2],
    next: i32,
}

impl Hotkeys {
    pub fn new(_hwnd: HWND) -> Self {
        Self {
            #[cfg(not(test))]
            hwnd: _hwnd,
            #[cfg(test)]
            registry: Default::default(),
            slots: [None; 2],
            next: 1,
        }
    }

    #[cfg(not(test))]
    fn register(&self, id: i32, key: Chord) -> bool {
        unsafe { RegisterHotKey(self.hwnd, id, key.mods | MOD_NOREPEAT, key.vk) != 0 }
    }

    #[cfg(not(test))]
    fn unregister(&self, id: i32) -> bool {
        unsafe { UnregisterHotKey(self.hwnd, id) != 0 }
    }

    pub fn bound(&self, index: usize) -> bool {
        self.slots.get(index).is_some_and(Option::is_some)
    }

    pub fn set(&mut self, index: usize, binding: &str) -> Result<(), &'static str> {
        let old = *self.slots.get(index).ok_or(INVALID)?;
        let replacement = if binding.is_empty() {
            None
        } else {
            let key = Chord::parse(binding).ok_or(INVALID)?;
            if old.is_some_and(|(_, active)| active == key) {
                return Ok(());
            }
            if self
                .slots
                .iter()
                .flatten()
                .any(|(_, active)| *active == key)
            {
                return Err("Already assigned to the other action.");
            }
            // Acquire first, so a conflict leaves the previous shortcut live.
            // Use fresh application-range IDs to ignore queued WM_HOTKEYs.
            let id = loop {
                let id = self.next;
                self.next = id % 0xbfff + 1;
                if !self.slots.iter().flatten().any(|(used, _)| *used == id) {
                    break id;
                }
            };
            if !self.register(id, key) {
                return Err(BUSY);
            }
            Some((id, key))
        };
        if let Some((id, _)) = old {
            if !self.unregister(id) {
                if let Some((new_id, _)) = replacement {
                    self.unregister(new_id);
                }
                return Err("Could not release the old shortcut.");
            }
        }
        self.slots[index] = replacement;
        Ok(())
    }

    pub fn action(&self, w: usize, l: isize) -> Option<usize> {
        let chord = u32::try_from(l).ok()? & !MOD_NOREPEAT;
        self.slots.iter().position(|slot| {
            slot.is_some_and(|(id, key)| id as usize == w && key.message() == chord)
        })
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        for (id, _) in self.slots.iter().flatten() {
            self.unregister(*id);
        }
    }
}

// Tests never register a shortcut on the user's desktop.
#[cfg(test)]
impl Hotkeys {
    fn register(&self, id: i32, key: Chord) -> bool {
        let mut held = self.registry.borrow_mut();
        if held.contains_key(&id) || held.values().any(|&other| other == key) {
            return false;
        }
        held.insert(id, key);
        true
    }

    fn unregister(&self, id: i32) -> bool {
        self.registry.borrow_mut().remove(&id).is_some()
    }

    pub fn message(&self, index: usize) -> (usize, isize) {
        let (id, key) = self.slots[index].unwrap();
        (id as usize, key.message() as isize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_and_config_agree() {
        assert_eq!(normalize(""), Some(String::new()));
        assert_eq!(normalize("alt + CTRL + h").as_deref(), Some("Ctrl+Alt+H"));
        for vk in 0..=255 {
            for mods in 0..=15 {
                if let Some(name) = binding(vk, mods) {
                    let key = Chord::parse(&name).unwrap();
                    assert_eq!((key.vk, key.mods), (vk, mods));
                    assert_eq!(normalize(&name), Some(name));
                }
            }
        }
        for bad in [
            "P",
            "Ctrl+",
            "Shift+X",
            "Win+U",
            "Ctrl+Ctrl+F2",
            "Alt+F4",
            "Alt+F12",
            "Alt+F01",
            "Alt+ø",
        ] {
            assert!(normalize(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn conflicts_keep_previous_shortcut_and_drop_releases_only_ours() {
        let mut keys = Hotkeys::new(std::ptr::null_mut());
        let registry = keys.registry.clone();
        registry
            .borrow_mut()
            .insert(99, Chord::parse("Alt+X").unwrap());
        assert_eq!(keys.set(0, "Alt+X"), Err(BUSY));
        assert!(!keys.bound(0));
        keys.set(0, "Ctrl+Alt+H").unwrap();
        keys.set(1, "Ctrl+Shift+F11").unwrap();
        let (w, l) = keys.message(0);
        assert!(keys.set(1, "Alt+Ctrl+H").is_err());
        assert_eq!(keys.set(0, "Alt+X"), Err(BUSY));
        assert_eq!(keys.action(w, l), Some(0));
        assert_eq!(keys.action(w, l | MOD_NOREPEAT as isize), Some(0));
        assert_eq!(keys.action(w, l ^ MOD_SHIFT as isize), None);
        keys.set(0, "Ctrl+4").unwrap();
        assert_eq!(keys.action(w, l), None);
        keys.set(0, "").unwrap();
        assert!(!keys.bound(0));
        assert_eq!(registry.borrow().len(), 2);
        drop(keys);
        assert_eq!(registry.borrow().len(), 1);
        assert!(registry.borrow().contains_key(&99));
    }
}
