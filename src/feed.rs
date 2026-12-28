//! Wake the Win32 message receiver after queueing a shared HTTP event.
pub use sidestep_core::feed::endpoint;
use std::{io, ops::Deref};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

pub struct Feed(sidestep_core::feed::Feed);

impl Feed {
    pub fn open(port: u16, window: HWND, message: u32) -> io::Result<Self> {
        let wake = window as usize;
        sidestep_core::feed::Feed::open(port, move || {
            if wake != 0 {
                // No heap pointers cross the window boundary.
                unsafe { PostMessageW(wake as HWND, message, 0, 0) };
            }
        })
        .map(Self)
    }
}

impl Deref for Feed {
    type Target = sidestep_core::feed::Feed;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
