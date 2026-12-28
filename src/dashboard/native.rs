//! The edit box exists only while typing a value. Using the system EDIT
//! control preserves caret, selection, undo, input methods and paste behavior.

use super::{
    controls::Rect,
    theme::{colorref, Palette},
};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::*,
            Input::KeyboardAndMouse::*,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
};

pub const EDIT_KEY: u32 = WM_APP + 45;
pub const BLUR: u32 = WM_APP + 46;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The canvas uses a single HWND. Announce keyboard navigation to listening
/// UI Automation clients without creating fake child windows or taking focus.
pub(super) fn announce_focus(hwnd: HWND, label: &str) {
    use windows_sys::{
        core::{s, IUnknown_Vtbl, BSTR, HRESULT},
        Win32::{
            Foundation::{SysAllocString, SysFreeString},
            System::LibraryLoader::GetProcAddress,
            UI::Accessibility::{
                NotificationKind_Other, NotificationProcessing_MostRecent, UiaClientsAreListening,
                UiaHostProviderFromHwnd,
            },
        },
    };
    type Notify = unsafe extern "system" fn(*mut std::ffi::c_void, i32, i32, BSTR, BSTR) -> HRESULT;
    unsafe {
        if cfg!(test) || GetFocus() != hwnd || UiaClientsAreListening() == 0 {
            return;
        }
        // This optional notification API was added in Windows 10 1709.
        let module = GetModuleHandleW(w!("uiautomationcore.dll"));
        if module.is_null() {
            return;
        }
        let Some(proc) = GetProcAddress(module, s!("UiaRaiseNotificationEvent")) else {
            return;
        };
        let notify: Notify = std::mem::transmute(proc);
        let mut provider = null_mut();
        if UiaHostProviderFromHwnd(hwnd, &mut provider) < 0 || provider.is_null() {
            return;
        }
        let text = SysAllocString(wide(label).as_ptr());
        let id = SysAllocString(w!("Sidestep.Settings.Focus"));
        if !text.is_null() && !id.is_null() {
            notify(
                provider,
                NotificationKind_Other,
                NotificationProcessing_MostRecent,
                text,
                id,
            );
        }
        SysFreeString(text);
        SysFreeString(id);
        let vtable = *provider.cast::<*const IUnknown_Vtbl>();
        ((*vtable).Release)(provider);
    }
}

pub struct Editor {
    pub hwnd: HWND,
    font: Cell<HFONT>,
}

impl Editor {
    pub fn new(parent: HWND, text: &str, bounds: Rect, scale: f32) -> Option<Self> {
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                w!("EDIT"),
                wide(text).as_ptr(),
                WS_CHILD | (ES_CENTER | ES_AUTOHSCROLL) as u32,
                0,
                0,
                1,
                1,
                parent,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if hwnd.is_null() {
                return None;
            }
            if SetWindowSubclass(hwnd, Some(edit_proc), 1, 0) == 0 {
                DestroyWindow(hwnd);
                return None;
            }
            let this = Editor {
                hwnd,
                font: Cell::new(null_mut()),
            };
            this.layout(bounds, scale);
            SendMessageW(hwnd, EM_SETLIMITTEXT, 32, 0);
            Some(this)
        }
    }

    pub fn show(hwnd: HWND) {
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            SetFocus(hwnd);
            SendMessageW(hwnd, EM_SETSEL, 0, -1);
        }
    }

    pub fn layout(&self, rect: Rect, scale: f32) {
        let r = rect.physical(scale);
        let pad = (4. * scale).round_ties_even().max(1.) as i32;
        unsafe {
            let font = CreateFontW(
                -(13. * scale).round_ties_even() as i32,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                DEFAULT_PITCH as u32,
                w!("Segoe UI Semibold"),
            );
            let dc = GetDC(self.hwnd);
            let old = SelectObject(dc, font);
            let mut metrics = TEXTMETRICW::default();
            GetTextMetricsW(dc, &mut metrics);
            SelectObject(dc, old);
            ReleaseDC(self.hwnd, dc);
            let height = (metrics.tmHeight + 1).min(r.bottom - r.top);
            SendMessageW(self.hwnd, WM_SETFONT, font as usize, 0);
            let previous = self.font.replace(font);
            if !previous.is_null() {
                DeleteObject(previous);
            }
            SetWindowPos(
                self.hwnd,
                null_mut(),
                r.left + pad,
                (r.top + r.bottom - height) / 2,
                r.right - r.left - 2 * pad,
                height,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }

    pub fn text(&self) -> String {
        let mut s = [0u16; 34];
        let n = unsafe { GetWindowTextW(self.hwnd, s.as_mut_ptr(), s.len() as i32) };
        String::from_utf16_lossy(&s[..n.max(0) as usize])
    }

    pub fn style(dc: HDC, colors: Palette) -> LRESULT {
        unsafe {
            let bg = colorref(colors.card);
            SetBkColor(dc, bg);
            SetTextColor(dc, colorref(colors.text));
            SetDCBrushColor(dc, bg);
            GetStockObject(DC_BRUSH) as LRESULT
        }
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        unsafe {
            RemoveWindowSubclass(self.hwnd, Some(edit_proc), 1);
            DestroyWindow(self.hwnd);
            if !self.font.get().is_null() {
                DeleteObject(self.font.get());
            }
        }
    }
}

unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match msg {
        WM_GETDLGCODE => return DLGC_WANTALLKEYS as LRESULT,
        WM_KEYDOWN if matches!(w as u16, VK_RETURN | VK_ESCAPE | VK_TAB) => {
            SendMessageW(GetParent(hwnd), EDIT_KEY, w, hwnd as isize);
            return 0;
        }
        WM_KEYDOWN if w as u16 == VK_A && GetKeyState(VK_CONTROL.into()) < 0 => {
            SendMessageW(hwnd, EM_SETSEL, 0, -1);
            return 0;
        }
        WM_CHAR if matches!(w as u16, 1 | VK_RETURN | VK_ESCAPE | VK_TAB) => return 0,
        WM_KILLFOCUS => {
            // Finish after the native focus transition has unwound. The parent
            // checks this HWND so stale blur messages cannot commit a new edit.
            PostMessageW(GetParent(hwnd), BLUR, 0, hwnd as isize);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, w, l)
}

pub struct Tooltip {
    hwnd: HWND,
    owner: HWND,
    text: RefCell<Vec<u16>>,
}

impl Tooltip {
    pub fn new(owner: HWND) -> Self {
        let hwnd = unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES,
            });
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                TOOLTIPS_CLASSW,
                null(),
                WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
                0,
                0,
                0,
                0,
                owner,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        let this = Self {
            hwnd,
            owner,
            text: RefCell::new(vec![0]),
        };
        if !hwnd.is_null() {
            unsafe {
                this.update(TTM_ADDTOOLW);
                for (key, delay) in [
                    (TTDT_INITIAL, 650),
                    (TTDT_RESHOW, 320),
                    (TTDT_AUTOPOP, 5000),
                ] {
                    SendMessageW(hwnd, TTM_SETDELAYTIME, key as usize, delay);
                }
                SendMessageW(hwnd, TTM_SETMAXTIPWIDTH, 0, 440);
            }
        }
        this
    }

    fn update(&self, msg: u32) {
        let info = TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: self.owner,
            uId: self.owner as usize,
            lpszText: self.text.borrow_mut().as_mut_ptr(),
            ..Default::default()
        };
        unsafe {
            SendMessageW(self.hwnd, msg, 0, &info as *const _ as isize);
        }
    }

    pub fn set(&self, text: &str) {
        if self.hwnd.is_null() {
            return;
        }
        unsafe {
            SendMessageW(self.hwnd, TTM_POP, 0, 0);
        }
        let previous = self.text.replace(wide(text));
        self.update(TTM_UPDATETIPTEXTW);
        drop(previous);
    }

    pub fn style(&self, colors: Palette) {
        if self.hwnd.is_null() {
            return;
        }
        unsafe {
            SendMessageW(
                self.hwnd,
                TTM_SETTIPBKCOLOR,
                colorref(colors.card) as usize,
                0,
            );
            SendMessageW(
                self.hwnd,
                TTM_SETTIPTEXTCOLOR,
                colorref(colors.text) as usize,
                0,
            );
        }
    }
}

impl Drop for Tooltip {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}
