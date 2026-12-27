//! TrackPopupMenu, MessageBox and file pickers run nested Windows message loops.
//! Release the main loop's borrow before opening them. Only time-sensitive
//! notices can run in that nested pump. User commands stay ordered in the queue.
use super::{App, Notice};
use std::cell::RefCell;

type Reply = Box<dyn FnOnce(&mut App)>;
pub(super) type Dialog = Box<dyn FnOnce() -> Reply>;
thread_local! {
    static SUSPENDED: RefCell<Option<App>> = const { RefCell::new(None) };
}

impl App {
    pub(super) fn dialog<R: 'static>(
        &mut self,
        open: impl FnOnce() -> R + 'static,
        apply: impl FnOnce(&mut App, R) + 'static,
    ) {
        self.dialogs.push_back(Box::new(move || {
            let result = open();
            Box::new(move |app| apply(app, result))
        }));
    }

    pub(super) fn run_dialogs(mut self) -> Self {
        while !self.exiting {
            let Some(open) = self.dialogs.pop_front() else {
                break;
            };
            SUSPENDED.set(Some(self));
            let reply = open();
            self = SUSPENDED.take().expect("dialog owns the suspended app");
            reply(&mut self);
        }
        self
    }
}

pub(crate) fn during_modal(notice: Notice) -> Option<Notice> {
    if !matches!(
        notice,
        Notice::Tick
            | Notice::Power
            | Notice::Signal(..)
            | Notice::Feed
            | Notice::Update
            | Notice::Flush
            | Notice::Taskbar
    ) {
        return Some(notice);
    }
    SUSPENDED.with(|slot| {
        let Ok(mut live) = slot.try_borrow_mut() else {
            return Some(notice);
        };
        let Some(app) = live.as_mut() else {
            return Some(notice);
        };
        if let Err(e) = app.dispatch(notice) {
            app.notify(&e, true);
        }
        None
    })
}
