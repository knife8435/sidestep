//! Validate stored shortcut chords without consulting the OS.
//! Numeric keys and modifiers are the stable Windows capture codes used by the
//! original preferences. Other backends can map them at registration time.

const MOD_ALT: u32 = 0x1;
const MOD_CONTROL: u32 = 0x2;
const MOD_SHIFT: u32 = 0x4;
const VK_F1: u32 = 0x70;
const VK_F4: u32 = 0x73;
const VK_F11: u32 = 0x7a;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    pub vk: u32,
    pub mods: u32,
}

impl Chord {
    fn new(vk: u32, mods: u32) -> Option<Self> {
        if mods & (MOD_CONTROL | MOD_ALT) == 0
            || mods & !(MOD_CONTROL | MOD_ALT | MOD_SHIFT) != 0
            || (mods == MOD_ALT && vk == VK_F4)
            || !(matches!(vk, 0x30..=0x39 | 0x41..=0x5a) || (VK_F1..=VK_F11).contains(&vk))
        {
            return None;
        }
        Some(Self { vk, mods })
    }

    pub fn parse(text: &str) -> Option<Self> {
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
                VK_F1 + key[1..].parse::<u32>().ok()? - 1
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
        if self.vk >= VK_F1 {
            name.push_str(&format!("F{}", self.vk - VK_F1 + 1));
        } else {
            name.push(self.vk as u8 as char);
        }
        name
    }

    /// Pack a shortcut for the Windows message adapter.
    pub fn message(self) -> u32 {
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
