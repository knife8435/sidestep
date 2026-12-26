//! Native, DPI-aware Windows setup dialogs. No browser or script runtime.
use crate::{download::INSTALLED, Outcome, VerifiedExe};
use std::{
    cell::Cell,
    mem::size_of,
    ptr::{null, null_mut},
    sync::atomic::{AtomicUsize, Ordering},
    thread::JoinHandle,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::HWND,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::*, WindowsAndMessaging::*},
    },
};

const TITLE: *const u16 = w!("Sidestep Setup");
const UI_ERROR: &str = "Setup could not open the Windows installation dialog.";
const INSTALL: i32 = 100;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn dialog() -> TASKDIALOGCONFIG {
    TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        hInstance: unsafe { GetModuleHandleW(null()) },
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION,
        dwCommonButtons: TDCBF_CANCEL_BUTTON,
        pszWindowTitle: TITLE,
        // MAKEINTRESOURCE(1) refers to the embedded Pip icon.
        Anonymous1: TASKDIALOGCONFIG_0 {
            pszMainIcon: std::ptr::without_provenance(1),
        },
        cxWidth: 270,
        ..Default::default()
    }
}

pub fn confirm(bytes: usize, offer_desktop: bool) -> Outcome<Option<bool>> {
    let title = wide(&format!("Install Sidestep {INSTALLED}"));
    let body = wide(&format!(
        "Setup will download the Sidestep app ({:.1} MB) from github.com/knife8435/sidestep and verify it.\r\n\r\nQuit Sidestep first. Setup adds Sidestep to the Start menu for your Windows account.",
        bytes as f64 / 1_000_000.0
    ));
    let action = TASKDIALOG_BUTTON {
        nButtonID: INSTALL,
        pszButtonText: w!("Download and install"),
    };
    let conf = TASKDIALOGCONFIG {
        pszMainInstruction: title.as_ptr(),
        pszContent: body.as_ptr(),
        cButtons: 1,
        pButtons: &action,
        nDefaultButton: INSTALL,
        pszVerificationText: if offer_desktop {
            w!("Create a desktop shortcut")
        } else {
            null()
        },
        ..dialog()
    };
    let mut selected = 0;
    let mut desktop = 0;
    if unsafe { TaskDialogIndirect(&conf, &mut selected, null_mut(), &mut desktop) } < 0 {
        return Err(UI_ERROR);
    }
    Ok((selected == INSTALL).then_some(desktop != 0))
}

struct Progress<'a> {
    worker: &'a JoinHandle<Outcome<VerifiedExe>>,
    received: &'a AtomicUsize,
    total: usize,
    finished: Cell<bool>,
}

// The synchronous dialog owns this callback's lifetime. Only the UI thread
// touches finished, including nested notifications from SendMessageW.
unsafe extern "system" fn tick(hwnd: HWND, msg: u32, _: usize, _: isize, data: isize) -> i32 {
    if msg == TDN_TIMER as u32 {
        let state = &*(data as *const Progress<'_>);
        let bytes = state.received.load(Ordering::Relaxed).min(state.total);
        SendMessageW(
            hwnd,
            TDM_SET_PROGRESS_BAR_POS as u32,
            bytes * 100 / state.total,
            0,
        );
        if state.worker.is_finished() && !state.finished.replace(true) {
            SendMessageW(hwnd, TDM_CLICK_BUTTON as u32, IDCANCEL as usize, 0);
        }
    }
    0
}

pub fn progress(
    worker: &JoinHandle<Outcome<VerifiedExe>>,
    received: &AtomicUsize,
    total: usize,
) -> Outcome<bool> {
    let state = Progress {
        worker,
        received,
        total,
        finished: Cell::new(false),
    };
    let title = wide(&format!("Downloading Sidestep {INSTALLED}"));
    let conf = TASKDIALOGCONFIG {
        pszMainInstruction: title.as_ptr(),
        pszContent: w!("Checking the release from github.com/knife8435/sidestep. Windows Installer will open when verification finishes."),
        dwFlags: TDF_SHOW_PROGRESS_BAR | TDF_CALLBACK_TIMER | TDF_ALLOW_DIALOG_CANCELLATION,
        pfCallback: Some(tick),
        lpCallbackData: &state as *const Progress<'_> as isize,
        ..dialog()
    };
    if unsafe { TaskDialogIndirect(&conf, null_mut(), null_mut(), null_mut()) } < 0 {
        return Err(UI_ERROR);
    }
    Ok(state.finished.get())
}

pub fn success(restart: bool) {
    let conf = TASKDIALOGCONFIG {
        dwCommonButtons: TDCBF_OK_BUTTON,
        pszMainInstruction: w!("Sidestep is installed"),
        pszContent: if restart {
            w!("Restart Windows, then open Sidestep from the Start menu.")
        } else {
            w!("Open Sidestep from the Start menu. To change settings, click Pip in the system tray.")
        },
        ..dialog()
    };
    unsafe {
        TaskDialogIndirect(&conf, null_mut(), null_mut(), null_mut());
    }
}

pub fn error(message: &str) {
    let message = wide(message);
    unsafe {
        MessageBoxW(null_mut(), message.as_ptr(), TITLE, MB_ICONWARNING | MB_OK);
    }
}
