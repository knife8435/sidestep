//! Tray icon and themed native menu popups, with Windows keyboard navigation.
use crate::{
    config::Preferences,
    dashboard::theme::{colorref, Palette},
    native::{self, wide},
    position::Monitor,
};
use sidestep_core::i18n::{self, tr};
use sidestep_core::platform::Visibility as PetVisibility;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Threading::GetCurrentThreadId,
        UI::{
            Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_SELECTED, ODT_MENU},
            Input::KeyboardAndMouse::VK_MENU,
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
};

pub struct Tray {
    data: NOTIFYICONDATAW,
}
impl Tray {
    pub fn new(receiver: HWND, icon: HICON) -> Self {
        let mut tray = Self {
            data: NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: receiver,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: native::TRAY,
                hIcon: icon,
                ..Default::default()
            },
        };
        tray.set_tip(None);
        tray.add();
        tray
    }
    pub fn add(&self) {
        self.publish(NIM_ADD);
    }
    fn publish(&self, operation: u32) {
        // Tests exercise the icon data and commands without touching Explorer.
        if !cfg!(test) {
            unsafe {
                Shell_NotifyIconW(operation, &self.data);
            }
        }
    }
    fn set_tip(&mut self, label: Option<&str>) {
        let text = i18n::format(
            "Sidestep  ·  {status}",
            &[("status", label.unwrap_or_else(|| tr("Open settings")))],
        );
        let mut data = [0u16; 128];
        for (dst, c) in data[..63].iter_mut().zip(text.encode_utf16()) {
            *dst = c;
        }
        if text.encode_utf16().count() > 63 {
            data[62] = '…' as u16;
            if (0xd800..=0xdbff).contains(&data[61]) {
                data[61] = '…' as u16;
                data[62] = 0;
            }
        }
        self.data.szTip = data;
    }
    pub fn tip(&mut self, label: Option<&str>) {
        self.set_tip(label);
        self.publish(NIM_MODIFY);
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        self.publish(NIM_DELETE);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Command {
    None,
    Open,
    Import,
    Visibility,
    Dodge,
    Labels,
    Bring,
    Quit,
    Check,
    Download,
    Auto,
    File,
    Folder,
    PastePetdex,
    Browse,
    Help,
    Remove,
}
use Command::{
    Bring, Browse, Dodge, File, Folder, Help, Import, Labels, Open, Quit, Remove, Visibility,
};
struct Item {
    cmd: Command,
    label: Vec<u16>,
    checked: bool,
    enabled: bool,
    children: Vec<Item>,
}
impl Item {
    fn new(cmd: Command, s: &str) -> Self {
        Self {
            cmd,
            label: wide(s),
            checked: false,
            enabled: true,
            children: Vec::new(),
        }
    }
    fn checked(mut self, check: bool) -> Self {
        self.checked = check;
        self
    }
    fn enabled(mut self, yes: bool) -> Self {
        self.enabled = yes;
        self
    }
    fn separator() -> Self {
        Self::new(Command::None, "").enabled(false)
    }
}
fn tray_items(
    p: &Preferences,
    visible: bool,
    status: PetVisibility,
    pet: &str,
    from_pet: bool,
) -> Vec<Item> {
    let pet_row = status
        .reason_key()
        .filter(|_| !from_pet && visible)
        .map_or_else(
            || i18n::format("Current pet · {name}", &[("name", pet)]),
            |key| tr(key).to_owned(),
        );
    let mut items = vec![
        Item::new(
            Visibility,
            tr(if visible { "Hide pet" } else { "Show pet" }),
        ),
        Item::new(Command::None, &pet_row).enabled(false),
        Item::new(
            Labels,
            tr(if p.show_activity {
                "Mute bubbles"
            } else {
                "Unmute bubbles"
            }),
        ),
        Item::new(Open, tr("Open settings")),
    ];
    if from_pet {
        // Keep Settings first in the pet's context menu. The tray uses its
        // own order, with the visibility toggle first.
        let settings = items.pop().expect("settings item");
        items.insert(0, settings);
        items.extend([
            Item::separator(),
            Item::new(Bring, tr("Bring to this screen")),
            Item::new(Dodge, tr("Dodge cursor")).checked(p.primary.dodge),
            Item::new(Import, tr("Import a pet…")),
        ]);
    }
    items.push(Item::new(Quit, tr("Quit")));
    items
}

// A held Alt unlocks the overlay, but its auto-repeat also cancels a native
// popup. Filter only repeats in this thread's menu loop, leaving fresh Alt
// presses, key releases and normal menu navigation to Windows.
struct PetMenuFilter(HHOOK);

#[cfg(test)]
thread_local! {
    pub(crate) static FILTERED_REPEATS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl PetMenuFilter {
    fn install() -> Self {
        unsafe extern "system" fn filter(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
            if code == MSGF_MENU as i32 && l != 0 {
                let msg = &*(l as *const MSG);
                if matches!(msg.message, WM_SYSKEYDOWN | WM_KEYDOWN)
                    && msg.wParam == VK_MENU as usize
                    && msg.lParam & (1 << 30) != 0
                {
                    #[cfg(test)]
                    FILTERED_REPEATS.set(FILTERED_REPEATS.get() + 1);
                    return 1;
                }
            }
            CallNextHookEx(null_mut(), code, w, l)
        }
        Self(unsafe {
            SetWindowsHookExW(WH_MSGFILTER, Some(filter), null_mut(), GetCurrentThreadId())
        })
    }
}

impl Drop for PetMenuFilter {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                UnhookWindowsHookEx(self.0);
            }
        }
    }
}

pub fn tray(
    at: POINT,
    p: &Preferences,
    visible: bool,
    status: PetVisibility,
    pet: &str,
    colors: Palette,
    from_pet: bool,
) -> impl FnOnce() -> Command + 'static {
    let items = tray_items(p, visible, status, pet, from_pet);
    move || {
        let _filter = from_pet.then(PetMenuFilter::install);
        popup(at, colors, items)
    }
}
pub fn import(x: i32, y: i32, colors: Palette) -> Command {
    popup(
        POINT { x, y },
        colors,
        vec![
            Item::new(File, tr("Choose a file…")),
            Item::new(Folder, tr("Choose a folder…")),
            Item::new(Command::PastePetdex, tr("Paste Petdex link…")),
            Item::separator(),
            Item::new(Browse, tr("Browse Petdex")),
            Item::new(Help, tr("Supported packs")),
        ],
    )
}
pub fn remove(x: i32, y: i32, colors: Palette) -> bool {
    popup(
        POINT { x, y },
        colors,
        vec![Item::new(Remove, tr("Remove from library"))],
    ) == Remove
}

struct Context {
    items: Vec<Item>,
    colors: Palette,
    scale: f64,
    regular: HFONT,
    bold: HFONT,
    background: HBRUSH,
}
impl Context {
    unsafe fn new(colors: Palette, scale: f64) -> Self {
        let font = |weight| {
            CreateFontW(
                -(12. * scale).round() as i32,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                w!("Segoe UI"),
            )
        };
        Self {
            items: Vec::new(),
            colors,
            scale,
            regular: font(400),
            bold: font(700),
            background: CreateSolidBrush(colorref(colors.card)),
        }
    }
    fn px(&self, v: i32) -> i32 {
        (self.scale * v as f64).round() as i32
    }
    fn font(&self, item: &Item) -> HFONT {
        if item.cmd == Open {
            self.bold
        } else {
            self.regular
        }
    }
    unsafe fn make(&mut self, items: Vec<Item>) -> HMENU {
        let m = CreatePopupMenu();
        if m.is_null() {
            return m;
        }
        let info = MENUINFO {
            cbSize: size_of::<MENUINFO>() as u32,
            fMask: MIM_STYLE | MIM_BACKGROUND,
            dwStyle: MNS_NOCHECK,
            hbrBack: self.background,
            ..Default::default()
        };
        SetMenuInfo(m, &info);
        for (i, mut item) in items.into_iter().enumerate() {
            let sub = if !item.children.is_empty() {
                self.make(std::mem::take(&mut item.children))
            } else {
                null_mut()
            };
            let info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_DATA
                    | MIIM_ID
                    | MIIM_FTYPE
                    | MIIM_STATE
                    | MIIM_STRING
                    | if !sub.is_null() { MIIM_SUBMENU } else { 0 },
                fType: MFT_OWNERDRAW,
                fState: if item.enabled {
                    MFS_ENABLED
                } else {
                    MFS_DISABLED
                },
                wID: item.cmd as u32,
                hSubMenu: sub,
                dwItemData: self.items.len() + 1,
                dwTypeData: item.label.as_mut_ptr(),
                ..Default::default()
            };
            let added = InsertMenuItemW(m, i as u32, 1, &info) != 0;
            if !sub.is_null() && !added {
                DestroyMenu(sub);
            }
            self.items.push(item);
        }
        m
    }
}
impl Drop for Context {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.regular);
            DeleteObject(self.bold);
            DeleteObject(self.background);
        }
    }
}
thread_local! {static ACTIVE:RefCell<Option<Context>>=const{RefCell::new(Option::None)};}

fn popup(at: POINT, colors: Palette, items: Vec<Item>) -> Command {
    let Ok(owner) = native::Window::menu_owner() else {
        return Command::None;
    };
    let scale = Monitor::at(at).scale;
    unsafe {
        let mut context = Context::new(colors, scale);
        let menu = context.make(items);
        if menu.is_null() {
            return Command::None;
        }
        ACTIVE.with(|slot| slot.replace(Some(context)));
        SetForegroundWindow(owner.0);
        let result = TrackPopupMenuEx(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            at.x,
            at.y,
            owner.0,
            null(),
        );
        PostMessageW(owner.0, WM_NULL, 0, 0);
        DestroyMenu(menu);
        ACTIVE
            .with(|slot| slot.take())
            .and_then(|ctx| {
                ctx.items
                    .iter()
                    .find(|i| i.enabled && i.cmd as i32 == result)
                    .map(|i| i.cmd)
            })
            .unwrap_or(Command::None)
    }
}
// WM_DRAWITEM / WM_MEASUREITEM carry Windows-owned structures for a synchronous call.
// Menu data contains a table index, never a pointer to Rust memory.
pub unsafe fn draw(_: HWND, msg: u32, l: isize) -> isize {
    if l == 0 {
        return 0;
    }
    ACTIVE.with(|slot| {
        let context = slot.borrow();
        let Some(c) = context.as_ref() else { return 0 };
        if msg == WM_MEASUREITEM {
            let m = &mut *(l as *mut MEASUREITEMSTRUCT);
            if m.CtlType != ODT_MENU {
                return 0;
            }
            let Some(item) = c.items.get(m.itemData.wrapping_sub(1)) else {
                return 0;
            };
            let dc = GetDC(null_mut());
            let old = SelectObject(dc, c.font(item));
            let mut size = SIZE::default();
            GetTextExtentPoint32W(
                dc,
                item.label.as_ptr(),
                (item.label.len() - 1) as i32,
                &mut size,
            );
            SelectObject(dc, old);
            ReleaseDC(null_mut(), dc);
            m.itemWidth = (size.cx + c.px(45)) as u32;
            m.itemHeight = c.px(if item.cmd == Command::None && item.label.len() == 1 {
                7
            } else {
                25
            }) as u32;
        } else {
            let d = &*(l as *const DRAWITEMSTRUCT);
            if d.CtlType != ODT_MENU {
                return 0;
            }
            let Some(item) = c.items.get(d.itemData.wrapping_sub(1)) else {
                return 0;
            };
            let selected = d.itemState & ODS_SELECTED != 0 && item.enabled;
            let p = c.colors;
            let dc = d.hDC;
            let saved = SaveDC(dc);
            let mut r = d.rcItem;
            let bg = CreateSolidBrush(colorref(if selected { p.mint } else { p.card }));
            FillRect(dc, &r, bg);
            DeleteObject(bg);
            let cy = (r.top + r.bottom) / 2;
            if item.cmd == Command::None && item.label.len() == 1 {
                let line = CreateSolidBrush(colorref(p.line));
                r.top = cy;
                r.bottom = cy + 1;
                r.left += c.px(4);
                r.right -= c.px(4);
                FillRect(dc, &r, line);
                DeleteObject(line);
            } else {
                SelectObject(dc, c.font(item));
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(
                    dc,
                    colorref(if !item.enabled {
                        p.muted
                    } else if selected {
                        p.green
                    } else {
                        p.text
                    }),
                );
                if item.checked {
                    let pen = CreatePen(PS_SOLID, c.px(2), colorref(p.green));
                    let old = SelectObject(dc, pen);
                    MoveToEx(dc, r.left + c.px(6), cy, null_mut());
                    LineTo(dc, r.left + c.px(10), cy + c.px(3));
                    LineTo(dc, r.left + c.px(16), cy - c.px(4));
                    SelectObject(dc, old);
                    DeleteObject(pen);
                }
                r.left += c.px(25);
                DrawTextW(
                    dc,
                    item.label.as_ptr(),
                    -1,
                    &mut r,
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                );
            }
            RestoreDC(dc, saved);
        }
        1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncating_a_localized_tray_tip_never_splits_a_surrogate_pair() {
        let mut tray = Tray {
            data: NOTIFYICONDATAW::default(),
        };
        for offset in [0, 1] {
            tray.set_tip(Some(&format!("{}{}", "a".repeat(offset), "🐾".repeat(45))));
            let tip = tray.data.szTip;
            let end = tip.iter().position(|v| *v == 0).unwrap();
            assert!(end <= 63);
            assert!(String::from_utf16(&tip[..end]).unwrap().ends_with('…'));
        }
    }

    #[test]
    fn tray_commands_and_pet_context() {
        let mut prefs = Preferences::default();
        let commands = |items: &[Item]| items.iter().map(|item| item.cmd).collect::<Vec<_>>();
        let items = tray_items(&prefs, true, PetVisibility::Idle, "Pip", false);
        assert_eq!(
            commands(&items),
            [Visibility, Command::None, Labels, Open, Quit]
        );
        assert_eq!(items[1].label, wide("Current pet · Pip"));
        assert!(!items[1].enabled);
        assert_eq!(items[2].label, wide("Mute bubbles"));
        prefs.show_activity = false;
        let items = tray_items(&prefs, false, PetVisibility::ManualHide, "Pip", true);
        assert_eq!(items[0].cmd, Open);
        assert_eq!(items[1].label, wide("Show pet"));
        assert_eq!(items[3].label, wide("Unmute bubbles"));
        assert!(commands(&items).contains(&Bring));
    }

    #[test]
    fn temporary_hide_reasons_leave_commands_and_pet_menu_intact() {
        let prefs = Preferences::default();
        for mask in 0..16 {
            let visible = mask & 8 == 0;
            let status = sidestep_core::platform::resolve_visibility(
                visible,
                mask & 4 != 0,
                mask & 2 != 0,
                mask & 1 != 0,
            );
            let items = tray_items(&prefs, visible, status, "Pip", false);
            assert_eq!(
                items.iter().map(|item| item.cmd).collect::<Vec<_>>(),
                [Visibility, Command::None, Labels, Open, Quit]
            );
            assert_eq!(
                items[0].label,
                wide(if visible { "Hide pet" } else { "Show pet" })
            );
            assert!(!items[1].enabled);
            assert_eq!(
                items[1].label,
                wide(match mask {
                    1 => "Hidden by app rule",
                    2..=3 => "Hidden in fullscreen",
                    4..=7 => "Hidden during screenshot",
                    _ => "Current pet · Pip",
                })
            );
            assert_eq!(
                tray_items(&prefs, visible, status, "Pip", true)[2].label,
                wide("Current pet · Pip")
            );
        }
    }

    #[test]
    fn windows_native_menu_counts_and_ids() {
        for scale in [1., 1.5, 2.] {
            unsafe {
                let mut ctx = Context::new(Palette::new(true), scale);
                let items = tray_items(
                    &Preferences::default(),
                    true,
                    PetVisibility::Idle,
                    "Pip",
                    false,
                );
                let root = ctx.make(items);
                assert!(!root.is_null());
                assert_eq!(GetMenuItemCount(root), 5);
                assert_eq!(GetMenuItemID(root, 0), Visibility as u32);
                assert_eq!(GetMenuItemID(root, 3), Open as u32);
                assert_eq!(GetMenuItemID(root, 4), Quit as u32);
                DestroyMenu(root);
            }
        }
    }
}
