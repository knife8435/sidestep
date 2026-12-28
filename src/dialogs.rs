//! Native pickers and explicit opt-in confirmations.
use crate::native::wide;
use sidestep_core::i18n::{self, tr};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr::null};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::{Com::CoTaskMemFree, DataExchange::*, Memory::*, Ole::CF_UNICODETEXT},
        UI::{Controls::Dialogs::*, Shell::*, WindowsAndMessaging::*},
    },
};

pub fn message(hwnd: HWND, title: &str, body: &str, flags: u32) -> bool {
    unsafe { MessageBoxW(hwnd, wide(body).as_ptr(), wide(tr(title)).as_ptr(), flags) == IDYES }
}
pub fn confirm(hwnd: HWND, title: &str, body: &str) -> bool {
    message(
        hwnd,
        title,
        body,
        MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
    )
}
pub fn petdex(hwnd: HWND) -> bool {
    unsafe {
        ShellExecuteW(
            hwnd,
            w!("open"),
            w!("https://petdex.dev/"),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as isize
            > 32
    }
}
pub fn files(hwnd: HWND) -> Vec<PathBuf> {
    let mut buffer = vec![0u16; 65536];
    let title = wide(tr("Import a pet pack"));
    let filter = filters(&[
        ("Pet packs", "*.zip;*.pet;*.json;*.webp;*.png;*.gif"),
        ("ZIP packs", "*.zip;*.pet"),
        ("Pack manifests", "*.json"),
        ("Sprite sheets and animations", "*.png;*.webp;*.gif"),
    ]);
    let mut picker = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrTitle: title.as_ptr(),
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_ALLOWMULTISELECT
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut picker) } == 0 {
        return vec![];
    }
    let mut parts = buffer
        .split(|v| *v == 0)
        .take_while(|s| !s.is_empty())
        .map(OsString::from_wide);
    let Some(first) = parts.next() else {
        return vec![];
    };
    let root = PathBuf::from(first);
    let files: Vec<_> = parts.map(|name| root.join(name)).collect();
    if files.is_empty() {
        vec![root]
    } else {
        files
    }
}
fn filters(entries: &[(&str, &str)]) -> Vec<u16> {
    entries
        .iter()
        .flat_map(|(label, pattern)| {
            tr(label)
                .encode_utf16()
                .chain([0])
                .chain(pattern.encode_utf16())
                .chain([0])
        })
        .chain([0])
        .collect()
}
pub fn executable(hwnd: HWND) -> Option<String> {
    let mut buffer = vec![0u16; 32_768];
    let title = wide(tr("Choose an application to hide Sidestep over"));
    let filter = filters(&[("Applications", "*.exe")]);
    let mut picker = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrTitle: title.as_ptr(),
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut picker) } == 0 {
        return None;
    }
    let end = buffer.iter().position(|&c| c == 0)?;
    let full = String::from_utf16(&buffer[..end]).ok()?;
    let leaf = full.rsplit(['\\', '/']).next()?;
    Some(leaf.to_owned())
}
pub fn folder(hwnd: HWND) -> Option<PathBuf> {
    let title = wide(tr(
        "Choose a pet pack, sprite sheet folder or PNG frame folder.",
    ));
    let picker = BROWSEINFOW {
        hwndOwner: hwnd,
        ulFlags: BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS | BIF_NONEWFOLDERBUTTON,
        lpszTitle: title.as_ptr(),
        ..Default::default()
    };
    unsafe {
        let item = SHBrowseForFolderW(&picker);
        if item.is_null() {
            return None;
        }
        let mut path = [0u16; MAX_PATH as usize];
        let ok = SHGetPathFromIDListW(item, path.as_mut_ptr());
        CoTaskMemFree(item.cast());
        if ok == 0 {
            return None;
        }
        Some(PathBuf::from(OsString::from_wide(
            &path[..path.iter().position(|c| *c == 0)?],
        )))
    }
}
// Called only when the user picks Paste Petdex link. Never read other formats
// or keep arbitrary clipboard text beyond this call.
pub fn pasted_pet(hwnd: HWND) -> Result<crate::petdex::Link, &'static str> {
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return Err("Clipboard unavailable. Please try again.");
        }
        let data = GetClipboardData(CF_UNICODETEXT as u32);
        let result = if data.is_null() {
            None
        } else {
            let len = (GlobalSize(data) / 2).min(2049);
            let ptr = GlobalLock(data).cast::<u16>();
            if ptr.is_null() {
                None
            } else {
                let link = parse_clipboard(std::slice::from_raw_parts(ptr, len));
                GlobalUnlock(data);
                link
            }
        };
        CloseClipboard();
        result.ok_or("Copy a pet page link from petdex.dev/pets/ and try again.")
    }
}

fn parse_clipboard(words: &[u16]) -> Option<crate::petdex::Link> {
    let end = words.iter().position(|&c| c == 0)?;
    let text = String::from_utf16(&words[..end]).ok()?;
    crate::petdex::Link::parse(&text)
}

#[test]
fn petdex_clipboard_requires_terminated_unicode_text() {
    assert_eq!(
        parse_clipboard(&wide(" https://petdex.dev/pets/cloud-cat/ "))
            .unwrap()
            .slug(),
        "cloud-cat"
    );
    assert!(parse_clipboard(&[0xd800, 0]).is_none());
    assert!(parse_clipboard(&[65]).is_none());
    assert!(parse_clipboard(&wide("unrelated clipboard text")).is_none());
}

pub fn copy(hwnd: HWND, content: &str) -> bool {
    let text = wide(content);
    // SetClipboardData takes ownership only on success.
    unsafe {
        let data = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2);
        if data.is_null() {
            return false;
        }
        let dst = GlobalLock(data);
        if dst.is_null() {
            GlobalFree(data);
            return false;
        }
        std::ptr::copy_nonoverlapping(text.as_ptr(), dst.cast::<u16>(), text.len());
        GlobalUnlock(data);
        if OpenClipboard(hwnd) == 0 {
            GlobalFree(data);
            return false;
        }
        let sent =
            EmptyClipboard() != 0 && !SetClipboardData(CF_UNICODETEXT as u32, data).is_null();
        CloseClipboard();
        if !sent {
            GlobalFree(data);
        }
        sent
    }
}
pub fn show_other(hwnd: HWND, endpoint: &str) -> Option<bool> {
    let exe = std::env::current_exe().ok()?;
    let cmd = format!("\"{}\" --signal other working", exe.display());
    let example = r#"{"source":"other","state":"thinking","ttl_seconds":5}"#;
    let msg=i18n::format("Any local tool can send a status. Use this command from its Windows hook or script.\r\n\r\n{cmd}\r\n\r\n\
        Replace “other” with codex, claude, antigravity, gemini, cursor, opencode, copilot, windsurf or aider.\r\n\r\n\
        The final word can be working, reading, editing, running, searching, delegating, thinking, reviewing, needs_approval, interrupted, flee, done, error or idle.\r\n\r\n\
        For HTTP, turn on Local API and POST JSON to {endpoint}\r\n{example}\r\n\r\n\
        Copy the example command to the clipboard?", &[("cmd", &cmd), ("endpoint", endpoint), ("example", example)]);
    message(
        hwnd,
        "Connect another tool",
        &msg,
        MB_YESNO | MB_ICONINFORMATION,
    )
    .then(|| copy(hwnd, &cmd))
}
pub fn help(hwnd: HWND) {
    message(hwnd,"Import a pet",tr("Drop a ZIP, pack folder, animated GIF or WebP, or a folder of PNG frames on this window. You can also pick a manifest or an 8 × 9 or 8 × 11 PNG or WebP sheet.\r\n\r\n\
        To import from Petdex, copy the pet page address, then choose Import → Paste Petdex link. You can also import the downloaded ZIP.\r\n\r\n\
        Codex and Petdex use pet.json. Claude Code community packs from CodePets use pack.json and one or more sheets. Account-bound buddies need a separate sprite export.\r\n\r\n\
        Sidestep only keeps the manifest and sprite images. Your originals stay in place."),MB_OK|MB_ICONINFORMATION);
}
