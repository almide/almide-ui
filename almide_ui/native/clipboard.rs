//! `clipboard` namespace — docs/abi.md §4.5. Writes and paste requests are
//! queued for the host loop, which owns the platform clipboard; a paste is
//! delivered as a text event.

#![allow(dead_code)]

use std::cell::{Cell, RefCell};

thread_local! {
    pub static PENDING_WRITE: RefCell<Option<String>> = const { RefCell::new(None) };
    pub static PENDING_PASTE: Cell<bool> = const { Cell::new(false) };
}

pub fn clipboard_write(ptr: i64, len: i64) {
    let s = crate::sys::string(ptr, len);
    PENDING_WRITE.with(|p| *p.borrow_mut() = Some(s));
}

/// The host loop reads the clipboard after the current event and delivers
/// its text as event 7 with `a = 3` (nothing when it holds no text).
pub fn clipboard_paste() -> i64 {
    PENDING_PASTE.with(|p| p.set(true));
    1
}

pub fn take_write() -> Option<String> {
    PENDING_WRITE.with(|p| p.borrow_mut().take())
}

pub fn take_paste() -> bool {
    PENDING_PASTE.with(|p| p.replace(false))
}
