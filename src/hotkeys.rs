//! Global shortcuts belong to the UI thread and its message-only window.
use windows_sys::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

const INVALID: &str = "Use Ctrl or Alt with A–Z, 0–9 or F1–F11.";
const BUSY: &str = "Shortcut unavailable. Choose another combination.";
const RELEASE_FAILED: &str = "Could not release the old shortcut.";

pub use sidestep_core::hotkeys::binding;
#[cfg(test)]
use sidestep_core::hotkeys::normalize;
use sidestep_core::hotkeys::Chord;

pub struct Hotkeys {
    #[cfg(not(test))]
    hwnd: HWND,
    #[cfg(test)]
    registry: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<i32, Chord>>>,
    #[cfg(test)]
    failed_releases: std::cell::Cell<usize>,
    slots: [Option<(i32, Chord)>; 2],
    pending_release: Option<i32>,
    next: i32,
}

impl Hotkeys {
    pub fn new(_hwnd: HWND) -> Self {
        Self {
            #[cfg(not(test))]
            hwnd: _hwnd,
            #[cfg(test)]
            registry: Default::default(),
            #[cfg(test)]
            failed_releases: Default::default(),
            slots: [None; 2],
            pending_release: None,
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
        if let Some(id) = self.pending_release {
            if !self.unregister(id) {
                return Err(RELEASE_FAILED);
            }
            self.pending_release = None;
        }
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
                    // Keep ownership even if Windows rejects both releases.
                    // Ignore this ID's messages and retry on rebind or exit.
                    if !self.unregister(new_id) {
                        self.pending_release = Some(new_id);
                    }
                }
                return Err(RELEASE_FAILED);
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
        if let Some(id) = self.pending_release {
            self.unregister(id);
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
        if self.failed_releases.get() > 0 {
            self.failed_releases.set(self.failed_releases.get() - 1);
            return false;
        }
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
    fn rollback_failures_keep_the_old_binding_and_release_the_replacement() {
        for retry in [false, true] {
            let mut keys = Hotkeys::new(std::ptr::null_mut());
            let registry = keys.registry.clone();
            keys.set(0, "Ctrl+A").unwrap();
            let (id, chord) = keys.message(0);
            keys.failed_releases.set(2);
            assert_eq!(
                keys.set(0, "Ctrl+B"),
                Err("Could not release the old shortcut.")
            );
            assert_eq!(keys.action(id, chord), Some(0));
            if retry {
                keys.set(0, "Ctrl+B").unwrap();
                assert_eq!(keys.action(id, chord), None);
                assert_eq!(registry.borrow().len(), 1);
            }
            drop(keys);
            assert!(registry.borrow().is_empty());
        }
    }

    #[test]
    fn wraparound_skips_live_ids_and_rejects_stale_or_malformed_messages() {
        let mut keys = Hotkeys::new(std::ptr::null_mut());
        keys.set(0, "Alt+T").unwrap();
        keys.next = 0xbfff;
        keys.set(1, "Alt+Y").unwrap();
        let (old_id, chord) = keys.message(1);
        assert_eq!(old_id, 0xbfff);
        keys.set(1, "Alt+Z").unwrap();
        let (new_id, next_chord) = keys.message(1);
        assert_eq!(new_id, 2);
        assert_eq!(keys.action(old_id, chord), None);
        assert_eq!(keys.action(new_id, chord), None);
        assert_eq!(keys.action(new_id, -1), None);
        assert_eq!(keys.action(usize::MAX, next_chord), None);
        assert_eq!(keys.action(new_id, next_chord), Some(1));
        assert!(keys.set(usize::MAX, "Ctrl+A").is_err());
        assert!(!keys.bound(usize::MAX));
        assert_eq!(keys.registry.borrow().len(), 2);
    }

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
