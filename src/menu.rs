//! Tray icon and themed native menu popups, with Windows keyboard navigation.
use crate::{
    config::Preferences,
    dashboard::{
        is_dark,
        theme::{colorref, Palette},
    },
    native::{self, wide},
    position::Monitor,
    update::Updater,
};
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
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &self.data);
        }
    }
    fn set_tip(&mut self, label: Option<&str>) {
        let text = format!("Sidestep  ·  {}", label.unwrap_or("Open settings"));
        let mut data = [0u16; 128];
        for (dst, c) in data[..63].iter_mut().zip(text.encode_utf16()) {
            *dst = c;
        }
        if text.encode_utf16().count() > 63 {
            data[62] = '…' as u16;
        }
        self.data.szTip = data;
    }
    pub fn tip(&mut self, label: Option<&str>) {
        self.set_tip(label);
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &self.data);
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data);
        }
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
    Updates,
    Status,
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
    Auto, Bring, Browse, Check, Dodge, Download, File, Folder, Help, Import, Labels, Open, Quit,
    Remove, Status, Updates, Visibility,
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
fn tray_items(p: &Preferences, visible: bool, u: &Updater) -> Vec<Item> {
    let mut sub = Item::new(Updates, &u.title());
    sub.children
        .push(Item::new(Status, u.status()).enabled(false));
    sub.children
        .push(Item::new(Check, "Check for updates").enabled(!u.busy()));
    if let Some(label) = u.action() {
        sub.children
            .push(Item::new(Download, label).enabled(!u.busy()));
    }
    sub.children.push(Item::separator());
    sub.children
        .push(Item::new(Auto, "Check on startup").checked(p.auto_update));
    vec![
        Item::new(Open, "Open Sidestep"),
        Item::new(Import, "Import a pet…"),
        Item::separator(),
        Item::new(Visibility, if visible { "Hide pet" } else { "Show pet" }),
        Item::new(Dodge, "Dodge cursor").checked(p.primary.dodge),
        Item::new(
            Labels,
            if p.speech_bubbles {
                "Show speech bubbles"
            } else {
                "Show activity labels"
            },
        )
        .checked(p.show_activity),
        Item::new(Bring, "Bring to this screen"),
        Item::separator(),
        sub,
        Item::new(Quit, "Quit Sidestep"),
    ]
}

// A held Alt unlocks the overlay, but its auto-repeat also cancels a native
// popup. Filter only repeats in this thread's menu loop, leaving fresh Alt
// presses, key releases and normal menu navigation to Windows.
struct PetMenuFilter(HHOOK);

impl PetMenuFilter {
    fn install() -> Self {
        unsafe extern "system" fn filter(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
            if code == MSGF_MENU as i32 && l != 0 {
                let msg = &*(l as *const MSG);
                if matches!(msg.message, WM_SYSKEYDOWN | WM_KEYDOWN)
                    && msg.wParam == VK_MENU as usize
                    && msg.lParam & (1 << 30) != 0
                {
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
    u: &Updater,
    from_pet: bool,
) -> impl FnOnce() -> Command + 'static {
    let items = tray_items(p, visible, u);
    let theme = p.theme.clone();
    move || {
        let _filter = from_pet.then(PetMenuFilter::install);
        popup(at, &theme, items)
    }
}
pub fn import(x: i32, y: i32, theme: &str) -> Command {
    popup(
        POINT { x, y },
        theme,
        vec![
            Item::new(File, "Choose a file…"),
            Item::new(Folder, "Choose a folder…"),
            Item::new(Command::PastePetdex, "Paste Petdex link…"),
            Item::separator(),
            Item::new(Browse, "Browse Petdex"),
            Item::new(Help, "Supported packs"),
        ],
    )
}
pub fn remove(x: i32, y: i32, theme: &str) -> bool {
    popup(
        POINT { x, y },
        theme,
        vec![Item::new(Remove, "Remove from library")],
    ) == Remove
}

struct Context {
    items: Vec<Item>,
    updates: Option<(HMENU, u32, HMENU)>,
    colors: Palette,
    scale: f64,
    regular: HFONT,
    bold: HFONT,
    background: HBRUSH,
}
impl Context {
    unsafe fn new(theme: &str, scale: f64) -> Self {
        let colors = Palette::new(is_dark(theme));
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
            updates: None,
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
            } else if !sub.is_null() && item.cmd == Updates {
                self.updates = Some((m, i as u32, sub));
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

// A worker can finish inside TrackPopupMenuEx's nested message loop. Keep the
// current mouse/keyboard selection and refresh the existing native menu. Never
// hold a mutable borrow during a call that can send WM_DRAWITEM synchronously.
pub fn update_completed(title: &str, status: &str, action: Option<&str>) {
    let Some((root, index, sub)) = ACTIVE.with(|s| s.borrow().as_ref()?.updates) else {
        return;
    };
    let replace = |menu, position, item: Item| {
        let mut label = item.label.clone();
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_DATA | MIIM_STATE | MIIM_STRING,
            fState: if item.enabled {
                MFS_ENABLED
            } else {
                MFS_DISABLED
            },
            dwTypeData: label.as_mut_ptr(),
            wID: item.cmd as u32,
            fType: MFT_OWNERDRAW,
            ..Default::default()
        };
        let insert = ACTIVE.with(|s| {
            let mut active = s.borrow_mut();
            let items = &mut active.as_mut().unwrap().items;
            if let Some(i) = items.iter().position(|old| old.cmd == item.cmd) {
                items[i] = item;
                info.dwItemData = i + 1;
                false
            } else {
                items.push(item);
                info.dwItemData = items.len();
                true
            }
        });
        unsafe {
            if insert {
                info.fMask |= MIIM_ID | MIIM_FTYPE;
                InsertMenuItemW(menu, position, 1, &info);
            } else {
                SetMenuItemInfoW(menu, position, 1, &info);
            }
        }
    };
    replace(root, index, Item::new(Updates, title));
    replace(sub, 0, Item::new(Status, status).enabled(false));
    replace(sub, 1, Item::new(Check, "Check for updates"));
    if let Some(label) = action {
        replace(sub, 2, Item::new(Download, label));
    }
}

fn popup(at: POINT, theme: &str, items: Vec<Item>) -> Command {
    let Ok(owner) = native::Window::menu_owner() else {
        return Command::None;
    };
    let scale = Monitor::at(at).scale;
    unsafe {
        let mut context = Context::new(theme, scale);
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
            m.itemHeight = c.px(if item.cmd == Command::None { 7 } else { 25 }) as u32;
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
            if item.cmd == Command::None {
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
    fn update_result_refreshes_open_menu() {
        let prefs = Preferences::default();
        let updater = Updater::new("", std::path::Path::new("."), null_mut(), 0);
        let mut items = tray_items(&prefs, true, &updater);
        items[8].children[1].enabled = false;
        unsafe {
            let mut ctx = Context::new("Dark", 1.);
            let root = ctx.make(items);
            let sub = GetSubMenu(root, 8);
            assert_eq!(GetMenuItemCount(sub), 4);
            assert_ne!(GetMenuState(sub, 1, MF_BYPOSITION) & MF_DISABLED, 0);
            ACTIVE.with(|s| s.replace(Some(ctx)));
            let next = crate::update::next_version();
            let title = format!("Update to {next}");
            let offer = format!("Version {next} available.");
            for (status, action) in [
                (offer.as_str(), "Download portable EXE"),
                ("EXE verified. Install manually.", "Show downloaded EXE"),
            ] {
                update_completed(&title, status, Some(action));
                assert_eq!(GetSubMenu(root, 8), sub);
                assert_eq!(GetMenuItemCount(sub), 5);
                assert_eq!(GetMenuState(sub, 1, MF_BYPOSITION) & MF_DISABLED, 0);
                assert_eq!(GetMenuItemID(sub, 2), Download as u32);
                assert_eq!(GetMenuItemID(sub, 4), Auto as u32);
                for (m, pos, text) in [
                    (root, 8, title.as_str()),
                    (sub, 0, status),
                    (sub, 2, action),
                ] {
                    let mut info = MENUITEMINFOW {
                        cbSize: size_of::<MENUITEMINFOW>() as u32,
                        fMask: MIIM_DATA | MIIM_FTYPE,
                        ..Default::default()
                    };
                    assert_ne!(GetMenuItemInfoW(m, pos, 1, &mut info), 0);
                    assert_ne!(info.fType & MFT_OWNERDRAW, 0);
                    ACTIVE.with(|s| {
                        let ctx = s.borrow();
                        let item = &ctx.as_ref().unwrap().items[info.dwItemData - 1];
                        assert_eq!(item.label, wide(text));
                    });
                }
            }
            DestroyMenu(root);
            ACTIVE.with(|s| s.take());
        }
    }

    #[test]
    fn windows_menu_items_and_dark_light_paint() {
        let _receiver = native::Window::receiver().unwrap();
        let owner = native::Window::menu_owner().unwrap();
        let prefs = Preferences::default();
        let mut updater = Updater::new("", std::path::Path::new("."), null_mut(), 0);
        updater.startup(true, 0);
        for (theme, scale) in [("Light", 1.), ("Dark", 1.5), ("System", 2.)] {
            unsafe {
                let mut ctx = Context::new(theme, scale);
                let menu = ctx.make(tray_items(&prefs, true, &updater));
                assert!(!menu.is_null());
                assert_eq!(GetMenuItemCount(menu), 10);
                assert_eq!(GetMenuItemID(menu, 3), Visibility as u32);
                assert_eq!(GetMenuItemID(menu, 9), Quit as u32);
                let sub = GetSubMenu(menu, 8);
                assert!(!sub.is_null());
                assert_eq!(GetMenuItemCount(sub), 4);
                assert_eq!(GetMenuItemID(sub, 1), Check as u32);
                assert_eq!(GetMenuItemID(sub, 3), Auto as u32);
                let mut info = MENUITEMINFOW {
                    cbSize: size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_DATA | MIIM_STATE | MIIM_FTYPE,
                    ..Default::default()
                };
                assert_ne!(GetMenuItemInfoW(sub, 0, 1, &mut info), 0);
                assert_ne!(info.fState & MFS_DISABLED, 0);
                assert_ne!(info.fType & MFT_OWNERDRAW, 0);
                assert_ne!(GetMenuItemInfoW(sub, 3, 1, &mut info), 0);
                let mut measure = MEASUREITEMSTRUCT {
                    CtlType: ODT_MENU,
                    itemData: info.dwItemData,
                    ..Default::default()
                };
                let bg = colorref(ctx.colors.mint);
                ACTIVE.with(|x| x.replace(Some(ctx)));
                assert_eq!(
                    SendMessageW(owner.0, WM_MEASUREITEM, 0, &mut measure as *mut _ as isize),
                    1
                );
                assert_eq!(measure.itemHeight, (25. * scale).round() as u32);
                assert!(measure.itemWidth > 80);
                let screen = GetDC(null_mut());
                let dc = CreateCompatibleDC(screen);
                let rect = RECT {
                    left: 0,
                    top: 0,
                    right: measure.itemWidth as i32,
                    bottom: measure.itemHeight as i32,
                };
                let bmp = CreateCompatibleBitmap(screen, rect.right, rect.bottom);
                let old = SelectObject(dc, bmp);
                let mut paint = DRAWITEMSTRUCT {
                    CtlType: ODT_MENU,
                    itemData: info.dwItemData,
                    itemState: ODS_SELECTED,
                    hDC: dc,
                    rcItem: rect,
                    ..Default::default()
                };
                assert_eq!(
                    SendMessageW(owner.0, WM_DRAWITEM, 0, &mut paint as *mut _ as isize),
                    1
                );
                assert_eq!(GetPixel(dc, 1, 1), bg);
                SelectObject(dc, old);
                DeleteObject(bmp);
                DeleteDC(dc);
                ReleaseDC(null_mut(), screen);
                DestroyMenu(menu);
                ACTIVE.with(|x| x.take());
            }
        }
    }
    #[test]
    fn tray_commands_and_updates() {
        let mut p = Preferences::default();
        let mut u = Updater::new("", std::path::Path::new("."), null_mut(), 0);
        assert!(u.startup(true, 0).is_none());
        let items = tray_items(&p, true, &u);
        assert!(items[4].checked && items[5].checked);
        assert_eq!(items[8].cmd, Updates);
        assert!(!items[8].children[0].enabled);
        assert!(items[8].children.last().unwrap().checked);
        p.auto_update = false;
        let items = tray_items(&p, false, &u);
        assert!(!items[8].children.last().unwrap().checked);
        assert_eq!(items[3].label, wide("Show pet"));
        assert_eq!(items[9].cmd, Quit);
    }
}
