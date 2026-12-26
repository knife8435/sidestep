//! Explorer file drops. OLE supplies hover/leave feedback. WM_DROPFILES also
//! works when a host thread cannot register an apartment drop target.
//! Only CF_HDROP file names cross into the application. Never request virtual
//! files, execute a shell effect or retain an IDataObject after the call.

use std::{
    ffi::{c_void, OsString},
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::Sender,
    },
};
use windows_sys::{
    core::{IID_IUnknown, IUnknown_Vtbl, GUID, HRESULT},
    Win32::{
        Foundation::{E_NOINTERFACE, E_POINTER, HWND, POINTL, S_OK},
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL},
            Ole::{RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop, CF_HDROP, DROPEFFECT_COPY},
        },
        UI::{
            Shell::{DragAcceptFiles, DragQueryFileW, HDROP},
            WindowsAndMessaging::{PostMessageW, WM_APP},
        },
    },
};

pub const FEEDBACK: u32 = WM_APP + 41;
pub const RECEIVED: u32 = WM_APP + 42;
type Raw = *mut c_void;

/// Caller retains ownership of the HDROP. The method copies file names so
/// ReleaseStgMedium (OLE) or DragFinish (WM_DROPFILES) can run immediately.
pub unsafe fn names(files: HDROP) -> Vec<PathBuf> {
    let mut result = Vec::new();
    if files.is_null() {
        return result;
    }
    let count = DragQueryFileW(files, u32::MAX, null_mut(), 0);
    for i in 0..count.min(512) {
        let size = DragQueryFileW(files, i, null_mut(), 0);
        if !(1..=32767).contains(&size) {
            continue;
        }
        let mut name = vec![0u16; size as usize + 1];
        if DragQueryFileW(files, i, name.as_mut_ptr(), size + 1) == size {
            result.push(PathBuf::from(OsString::from_wide(&name[..size as usize])));
        }
    }
    result
}

// windows-sys exposes the OLE functions with void* for interface arguments.
// The ABI below is the IDropTarget vtable and the prefix of IDataObject up
// through QueryGetData. Reference counting follows RegisterDragDrop's contract.
#[repr(C)]
struct DataTable {
    unknown: IUnknown_Vtbl,
    get_data: unsafe extern "system" fn(Raw, *const FORMATETC, *mut STGMEDIUM) -> HRESULT,
    get_data_here: unsafe extern "system" fn(Raw, *const FORMATETC, *mut STGMEDIUM) -> HRESULT,
    query_data: unsafe extern "system" fn(Raw, *const FORMATETC) -> HRESULT,
}

#[repr(C)]
struct Table {
    unknown: IUnknown_Vtbl,
    enter: unsafe extern "system" fn(Raw, Raw, u32, POINTL, *mut u32) -> HRESULT,
    over: unsafe extern "system" fn(Raw, u32, POINTL, *mut u32) -> HRESULT,
    leave: unsafe extern "system" fn(Raw) -> HRESULT,
    receive: unsafe extern "system" fn(Raw, Raw, u32, POINTL, *mut u32) -> HRESULT,
}

#[repr(C)]
struct Target {
    table: &'static Table,
    refs: AtomicU32,
    hwnd: HWND,
    accept: AtomicBool,
    tx: Sender<Vec<PathBuf>>,
}

static TABLE: Table = Table {
    unknown: IUnknown_Vtbl {
        QueryInterface: query,
        AddRef: retain,
        Release: release,
    },
    enter,
    over,
    leave,
    receive,
};

pub fn register(hwnd: HWND, tx: Sender<Vec<PathBuf>>) -> bool {
    let target = Box::into_raw(Box::new(Target {
        table: &TABLE,
        refs: AtomicU32::new(1),
        hwnd,
        accept: AtomicBool::new(false),
        tx,
    }));
    unsafe {
        let registered = RegisterDragDrop(hwnd, target.cast()) >= 0;
        // On success OLE holds a reference until RevokeDragDrop.
        release(target.cast());
        if !registered {
            DragAcceptFiles(hwnd, 1);
        }
        registered
    }
}

pub fn unregister(hwnd: HWND, registered: bool) {
    unsafe {
        if registered {
            RevokeDragDrop(hwnd);
        } else {
            DragAcceptFiles(hwnd, 0);
        }
    }
}

unsafe extern "system" fn query(this: Raw, iid: *const GUID, out: *mut Raw) -> HRESULT {
    const IDROP: GUID = GUID::from_u128(0x00000122_0000_0000_c000_000000000046);
    if iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    *out = null_mut();
    let id = &*iid;
    let same =
        |k: GUID| (id.data1, id.data2, id.data3, id.data4) == (k.data1, k.data2, k.data3, k.data4);
    if !same(IID_IUnknown) && !same(IDROP) {
        return E_NOINTERFACE;
    }
    retain(this);
    *out = this;
    S_OK
}

unsafe extern "system" fn retain(this: Raw) -> u32 {
    (*this.cast::<Target>())
        .refs
        .fetch_add(1, Ordering::Relaxed)
        + 1
}

unsafe extern "system" fn release(this: Raw) -> u32 {
    let n = (*this.cast::<Target>()).refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if n == 0 {
        drop(Box::from_raw(this.cast::<Target>()));
    }
    n
}

fn format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP,
        dwAspect: DVASPECT_CONTENT,
        lindex: -1,
        tymed: TYMED_HGLOBAL as u32,
        ..Default::default()
    }
}

unsafe extern "system" fn enter(
    this: Raw,
    data: Raw,
    key: u32,
    pt: POINTL,
    effect: *mut u32,
) -> HRESULT {
    if data.is_null() || effect.is_null() {
        return E_POINTER;
    }
    let target = &*this.cast::<Target>();
    let table = &**data.cast::<*const DataTable>();
    let accept = (table.query_data)(data, &format()) == S_OK && *effect & DROPEFFECT_COPY != 0;
    target.accept.store(accept, Ordering::Relaxed);
    PostMessageW(target.hwnd, FEEDBACK, accept as usize, 0);
    over(this, key, pt, effect)
}

unsafe extern "system" fn over(this: Raw, _: u32, _: POINTL, effect: *mut u32) -> HRESULT {
    if effect.is_null() {
        return E_POINTER;
    }
    let target = &*this.cast::<Target>();
    *effect &= if target.accept.load(Ordering::Relaxed) {
        DROPEFFECT_COPY
    } else {
        0
    };
    S_OK
}

unsafe extern "system" fn leave(this: Raw) -> HRESULT {
    let target = &*this.cast::<Target>();
    target.accept.store(false, Ordering::Relaxed);
    PostMessageW(target.hwnd, FEEDBACK, 0, 0);
    S_OK
}

unsafe extern "system" fn receive(
    this: Raw,
    data: Raw,
    _: u32,
    _: POINTL,
    effect: *mut u32,
) -> HRESULT {
    if data.is_null() || effect.is_null() {
        return E_POINTER;
    }
    let target = &*this.cast::<Target>();
    let accepted = target.accept.load(Ordering::Relaxed) && *effect & DROPEFFECT_COPY != 0;
    leave(this);
    *effect = 0;
    if !accepted {
        return S_OK;
    }
    let table = &**data.cast::<*const DataTable>();
    let mut medium = STGMEDIUM::default();
    if (table.get_data)(data, &format(), &mut medium) == S_OK {
        if medium.tymed == TYMED_HGLOBAL as u32 {
            let paths = names(medium.u.hGlobal);
            if !paths.is_empty() && target.tx.send(paths).is_ok() {
                *effect = DROPEFFECT_COPY;
                PostMessageW(target.hwnd, RECEIVED, 0, 0);
            }
        }
        ReleaseStgMedium(&mut medium);
    }
    S_OK
}
