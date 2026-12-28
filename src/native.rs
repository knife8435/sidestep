//! Process identity, message-only receiver and Win32 dispatch.
//! The outer loop drains commands after DispatchMessage. During native dialogs
//! the nested message loop can continue to deliver timer and activity events.
use crate::activity::{AGENTS, SIGNALS};
use std::{
    cell::RefCell,
    collections::VecDeque,
    io,
    ptr::{null, null_mut},
    sync::OnceLock,
    thread,
    time::Duration,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::{
            LibraryLoader::GetModuleHandleW,
            Ole::{OleInitialize, OleUninitialize},
            Threading::CreateMutexW,
        },
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

// Synthetic receivers must never claim a signal intended for the user's pet.
#[cfg(test)]
const TITLE: &str = "Sidestep.Rust.Tests.v1";
#[cfg(not(test))]
const TITLE: &str = "Sidestep.Rust.Desktop.v1";
pub(crate) const SIGNAL: u32 = WM_APP + 721;
const OPEN: u32 = SIGNAL + 1;
pub const TRAY: u32 = SIGNAL + 2;
pub const UI: u32 = SIGNAL + 3;
pub const FEED: u32 = SIGNAL + 4;
pub const UPDATE: u32 = SIGNAL + 5;
pub const PETDEX: u32 = SIGNAL + 6;
static TASKBAR: OnceLock<u32> = OnceLock::new();
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn pointer() -> Option<POINT> {
    let mut p = POINT::default();
    (unsafe { GetCursorPos(&mut p) } != 0).then_some(p)
}
pub fn modifier() -> bool {
    unsafe { GetAsyncKeyState(VK_MENU as i32) < 0 || GetAsyncKeyState(VK_SHIFT as i32) < 0 }
}
pub fn primary_button() -> bool {
    unsafe {
        GetAsyncKeyState(if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        } as i32)
            < 0
    }
}
pub enum Notice {
    Show,
    Signal(&'static str, &'static str),
    Tray(POINT),
    PetMenu(POINT),
    Hotkey(usize, isize),
    Grab(POINT),
    Drop(Option<POINT>),
    Display,
    Power,
    Taskbar,
    Dashboard,
    Feed,
    Update,
    Petdex,
    Tick,
    Quit,
    Flush,
}
thread_local! {static QUEUE:RefCell<VecDeque<Notice>>=const{RefCell::new(VecDeque::new())};}
fn push(event: Notice) {
    let Some(event) = crate::app::during_modal(event) else {
        return;
    };
    QUEUE.with(|q| {
        let mut q = q.borrow_mut();
        if matches!(event, Notice::Tick) && matches!(q.back(), Some(Notice::Tick)) {
            return;
        }
        if q.len() < 1024 || matches!(event, Notice::Quit | Notice::Flush) {
            q.push_back(event);
        }
    });
}
pub fn notice() -> Option<Notice> {
    QUEUE.with(|q| q.borrow_mut().pop_front())
}

fn post(message: u32, w: usize, l: isize) -> bool {
    unsafe {
        let h = FindWindowExW(HWND_MESSAGE, null_mut(), null(), wide(TITLE).as_ptr());
        !h.is_null() && PostMessageW(h, message, w, l) != 0
    }
}
pub fn signal(agent: &str, state: &str) -> bool {
    let state = match state {
        "needs_approval" => "waiting",
        "error" => "failed",
        s => s,
    };
    let Some(a) = AGENTS.iter().position(|v| *v == agent) else {
        return false;
    };
    let Some(s) = SIGNALS.iter().position(|v| *v == state) else {
        return false;
    };
    post(SIGNAL, a + 1, s as isize + 1)
}

pub struct Instance(HANDLE);
impl Instance {
    pub fn acquire(at_sign_in: bool) -> Result<Option<Self>, String> {
        // Keep the name alive until the status of CreateMutexW is captured.
        let name = wide(&format!("Local\\{TITLE}"));
        let mutex = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        let status = unsafe { GetLastError() };
        if mutex.is_null() {
            return Err(io::Error::last_os_error().to_string());
        }
        if status == ERROR_ALREADY_EXISTS {
            unsafe {
                CloseHandle(mutex);
            }
            if at_sign_in {
                return Ok(None);
            }
            for _ in 0..12 {
                if post(OPEN, 0, 0) {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            return Ok(None);
        }
        Ok(Some(Self(mutex)))
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

pub struct Apartment;
impl Apartment {
    pub fn start() -> Result<Self, String> {
        if unsafe { OleInitialize(null()) } < 0 {
            Err("Could not initialize Windows drag and drop.".into())
        } else {
            Ok(Self)
        }
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            OleUninitialize();
        }
    }
}

unsafe extern "system" fn receiver(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        SIGNAL => {
            if let (Some(&agent), Some(&state)) = (
                AGENTS.get(w.wrapping_sub(1)),
                SIGNALS.get((l as usize).wrapping_sub(1)),
            ) {
                push(Notice::Signal(agent, state));
            }
        }
        OPEN if w == 0 && l == 0 => push(Notice::Show),
        TRAY => match l as u32 {
            WM_LBUTTONUP => push(Notice::Show),
            WM_RBUTTONUP | WM_CONTEXTMENU => push(Notice::Tray(pointer().unwrap_or_default())),
            _ => {}
        },
        UI => push(Notice::Dashboard),
        FEED => push(Notice::Feed),
        UPDATE => push(Notice::Update),
        PETDEX => push(Notice::Petdex),
        WM_HOTKEY => push(Notice::Hotkey(w, l)),
        WM_TIMER if w == 1 => push(Notice::Tick),
        WM_CLOSE => push(Notice::Quit),
        WM_DRAWITEM | WM_MEASUREITEM if w == 0 => return crate::menu::draw(hwnd, msg, l),
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}
unsafe extern "system" fn layer(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    let interactive = || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT == 0;
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_NCHITTEST => {
            return if interactive() {
                HTCLIENT as isize
            } else {
                HTTRANSPARENT as isize
            }
        }
        WM_SETCURSOR if interactive() => {
            SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL));
            return 1;
        }
        WM_LBUTTONDOWN if interactive() => {
            if let Some(p) = pointer() {
                SetCapture(hwnd);
                push(Notice::Grab(p));
            }
        }
        WM_LBUTTONUP if GetCapture() == hwnd => {
            push(Notice::Drop(pointer()));
            ReleaseCapture();
        }
        WM_CANCELMODE | WM_CAPTURECHANGED => push(Notice::Drop(None)),
        WM_RBUTTONUP if interactive() => {
            if let Some(p) = pointer() {
                push(Notice::PetMenu(p));
            }
        }
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
            push(Notice::Display)
        }
        // Broadcasts reach the top-level overlay, not the message-only receiver.
        WM_POWERBROADCAST => {
            if matches!(
                w as u32,
                PBT_APMPOWERSTATUSCHANGE | PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND
            ) {
                push(Notice::Power);
            }
            return 1;
        }
        WM_QUERYENDSESSION => {
            push(Notice::Flush);
            return 1;
        }
        WM_ENDSESSION if w != 0 => push(Notice::Quit),
        WM_CLOSE => {}
        _ if TASKBAR.get() == Some(&msg) && msg != 0 => push(Notice::Taskbar),
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}
pub struct Window(pub HWND);
impl Window {
    fn create(title: &str, message_only: bool) -> Result<Self, String> {
        let name = if message_only {
            w!("Sidestep.Rust.Events")
        } else {
            w!("Sidestep.Rust.Layer")
        };
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(if message_only { receiver } else { layer }),
                lpszClassName: name,
                hInstance: instance,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(io::Error::last_os_error().to_string());
            }
            TASKBAR.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")));
            let ex = if message_only {
                0
            } else {
                WS_EX_NOACTIVATE
                    | WS_EX_LAYERED
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_TRANSPARENT
            };
            let window = CreateWindowExW(
                ex,
                name,
                wide(title).as_ptr(),
                if message_only { 0 } else { WS_POPUP },
                0,
                0,
                1,
                1,
                if message_only {
                    HWND_MESSAGE
                } else {
                    null_mut()
                },
                null_mut(),
                instance,
                null(),
            );
            if window.is_null() {
                return Err(io::Error::last_os_error().to_string());
            }
            Ok(Self(window))
        }
    }
    pub fn receiver() -> Result<Self, String> {
        Self::create(TITLE, true)
    }
    pub fn menu_owner() -> Result<Self, String> {
        // The receiver class has already been registered. Use a hidden
        // top-level owner so a click elsewhere dismisses the tray menu.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("Sidestep.Rust.Events"),
                null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if hwnd.is_null() {
            Err(io::Error::last_os_error().to_string())
        } else {
            Ok(Self(hwnd))
        }
    }
    pub fn overlay(title: &str) -> Result<Self, String> {
        Self::create(title, false)
    }
    pub fn timer(&self, ms: u32) {
        unsafe {
            if ms == 0 {
                KillTimer(self.0, 1);
            } else {
                SetTimer(self.0, 1, ms, None);
            }
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
pub fn icon() -> HICON {
    unsafe { LoadIconW(GetModuleHandleW(null()), 1usize as _) }
}
pub fn pump() -> bool {
    unsafe {
        let mut msg = MSG::default();
        if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
            return false;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
        true
    }
}
