//! `sys` namespace — docs/abi.md §4.1 — for natively built apps.
//!
//! The state here belongs to the host loop in `host.rs`: the event data
//! buffer it fills before each dispatch, the frame request flag it polls,
//! and the cursor/title it applies to the window.

#![allow(dead_code)]

use std::cell::RefCell;
use std::time::Instant;

pub const ABI_VERSION: i64 = 2;

pub struct SysState {
    pub start: Instant,
    pub event_data: Vec<u8>,
    pub frame_requested: bool,
    pub cursor: Option<i64>,
    pub title: Option<String>,
    pub exit_code: Option<i64>,
    pub open_urls: Vec<String>,
    pub location: Option<String>,
    pub frame_deadline: Option<f64>,
}

thread_local! {
    pub static STATE: RefCell<SysState> = RefCell::new(SysState {
        start: Instant::now(),
        event_data: Vec::new(),
        frame_requested: true,
        cursor: None,
        title: None,
        exit_code: None,
        open_urls: Vec::new(),
        location: None,
        frame_deadline: None,
    });
}

pub(crate) fn slice<'a>(ptr: i64, len: i64) -> &'a [u8] {
    if ptr == 0 || len <= 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(ptr as usize as *const u8, len as usize) }
    }
}

pub(crate) fn slice_mut<'a>(ptr: i64, len: i64) -> &'a mut [u8] {
    if ptr == 0 || len <= 0 {
        &mut []
    } else {
        unsafe { std::slice::from_raw_parts_mut(ptr as usize as *mut u8, len as usize) }
    }
}

pub(crate) fn string(ptr: i64, len: i64) -> String {
    String::from_utf8_lossy(slice(ptr, len)).into_owned()
}

/// Copy `src` into the guest buffer; returns the bytes written.
pub(crate) fn fill(src: &[u8], ptr: i64, len: i64) -> i64 {
    let dst = slice_mut(ptr, len);
    let n = src.len().min(dst.len());
    dst[..n].copy_from_slice(&src[..n]);
    n as i64
}

// ── async results (event 10) ──
//
// Work that finishes off the UI thread (HTTP, the playground's runner, file
// dialogs) posts its results here; the host loop delivers them as event 10.
// The waker nudges a sleeping event loop; `in_flight` lets headless runs wait.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, OnceLock};

static RESULTS: Mutex<Vec<(i64, i64, Vec<u8>)>> = Mutex::new(Vec::new());
static IN_FLIGHT: AtomicI64 = AtomicI64::new(0);
static NEXT_ID: AtomicI64 = AtomicI64::new(1);
static WAKER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// A fresh request id, unique across every namespace.
pub fn next_request_id() -> i64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// Mark one piece of async work as started; pair with `finish_async`.
pub fn begin_async() {
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
}

/// Queue an intermediate result (e.g. a streamed chunk). Any thread.
pub fn post_result(id: i64, status: i64, body: Vec<u8>) {
    RESULTS.lock().unwrap().push((id, status, body));
    if let Some(w) = WAKER.get() { w(); }
}

/// Queue the final result (if any) and end the work started by `begin_async`.
pub fn finish_async(id: i64, status: i64, body: Option<Vec<u8>>) {
    if let Some(b) = body { RESULTS.lock().unwrap().push((id, status, b)); }
    IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    if let Some(w) = WAKER.get() { w(); }
}

pub fn in_flight() -> i64 {
    IN_FLIGHT.load(Ordering::SeqCst)
}

pub fn take_results() -> Vec<(i64, i64, Vec<u8>)> {
    std::mem::take(&mut *RESULTS.lock().unwrap())
}

pub fn set_waker(f: Box<dyn Fn() + Send + Sync>) {
    let _ = WAKER.set(f);
}

pub fn set_event_data(data: &[u8]) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.event_data.clear();
        s.event_data.extend_from_slice(data);
    });
}

pub fn take_frame_request() -> bool {
    STATE.with(|s| std::mem::replace(&mut s.borrow_mut().frame_requested, false))
}

// ── assets ──

/// Directories searched for bundled assets, in order.
pub fn asset_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    // A path list (`:`-separated, `;` on Windows): app assets, then shared ones.
    if let Some(d) = std::env::var_os("ALMIDE_UI_ASSETS") {
        dirs.extend(std::env::split_paths(&d));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.join("assets"));
            // macOS bundle: Contents/MacOS/<exe> -> Contents/Resources/assets
            dirs.push(dir.join("../Resources/assets"));
        }
    }
    dirs.push("assets".into());
    dirs
}

fn read_asset(name: &str) -> Option<Vec<u8>> {
    if name.contains("..") {
        return None;
    }
    // Android: assets live inside the APK, read through the AssetManager.
    #[cfg(target_os = "android")]
    if let Some(app) = crate::host::android_app() {
        let path = std::ffi::CString::new(name).ok()?;
        let mut a = app.asset_manager().open(&path)?;
        return a.buffer().ok().map(|b| b.to_vec());
    }
    asset_dirs().into_iter().find_map(|d| std::fs::read(d.join(name)).ok())
}

thread_local! {
    static ASSET_CACHE: RefCell<Option<(String, Vec<u8>)>> = const { RefCell::new(None) };
}

pub(crate) fn with_asset<R>(name: &str, f: impl FnOnce(Option<&[u8]>) -> R) -> R {
    ASSET_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.as_ref().map(|(n, _)| n.as_str()) != Some(name) {
            *c = read_asset(name).map(|d| (name.to_string(), d));
        }
        f(c.as_ref().map(|(_, d)| d.as_slice()))
    })
}

// ── @extern(rust, "crate::sys", …) ──

pub fn abi_version() -> i64 { ABI_VERSION }

pub fn run() {
    crate::host::run();
}

pub fn request_frame() {
    STATE.with(|s| s.borrow_mut().frame_requested = true);
}

/// A frame `ms` from now (timers: debounced checks, caret blink). The host
/// loop wakes at the earliest deadline.
pub fn request_frame_after(ms: f64) {
    let at = now_ms() + ms.max(0.0);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.frame_deadline = Some(s.frame_deadline.map_or(at, |d: f64| d.min(at)));
    });
}

/// Take the pending deadline if it has passed (it then counts as a frame
/// request); otherwise leave it and return it for the loop's wait.
pub fn due_deadline() -> Option<f64> {
    let now = now_ms();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        match s.frame_deadline {
            Some(d) if d <= now => { s.frame_deadline = None; s.frame_requested = true; None }
            other => other,
        }
    })
}

pub fn now_ms() -> f64 {
    STATE.with(|s| s.borrow().start.elapsed().as_secs_f64() * 1000.0)
}

pub fn log(ptr: i64, len: i64) {
    log_line(&string(ptr, len));
}

/// Android system property (`adb shell setprop debug.almide_ui.… 1`): test
/// hooks, since an activity gets no environment variables.
#[cfg(target_os = "android")]
pub fn android_prop(name: &str) -> Option<String> {
    extern "C" {
        fn __system_property_get(name: *const std::ffi::c_char, value: *mut std::ffi::c_char) -> i32;
    }
    let name = std::ffi::CString::new(name).ok()?;
    let mut buf = [0 as std::ffi::c_char; 92]; // PROP_VALUE_MAX
    let n = unsafe { __system_property_get(name.as_ptr(), buf.as_mut_ptr()) };
    if n <= 0 { return None }
    let bytes: Vec<u8> = buf[..n as usize].iter().map(|&c| c as u8).collect();
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// A test hook switch: `ALMIDE_UI_<NAME>=1`, or on Android the system property
/// `debug.almide_ui.<name>` = 1.
pub fn test_flag(name: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        static CACHE: std::sync::Mutex<Vec<(String, bool)>> = std::sync::Mutex::new(Vec::new());
        let mut c = CACHE.lock().unwrap();
        if let Some((_, v)) = c.iter().find(|(n, _)| n == name) { return *v }
        let v = android_prop(&format!("debug.almide_ui.{}", name.to_lowercase())).is_some_and(|v| v == "1");
        c.push((name.to_string(), v));
        v
    }
    #[cfg(not(target_os = "android"))]
    std::env::var(format!("ALMIDE_UI_{name}")).is_ok_and(|v| v == "1")
}

/// stderr, or logcat on Android (where stderr goes nowhere).
pub fn log_line(s: &str) {
    #[cfg(target_os = "android")]
    {
        #[link(name = "log")]
        extern "C" {
            fn __android_log_write(prio: i32, tag: *const std::ffi::c_char, text: *const std::ffi::c_char) -> i32;
        }
        let text = std::ffi::CString::new(s.replace('\0', " ")).unwrap_or_default();
        // 4 = ANDROID_LOG_INFO
        unsafe { __android_log_write(4, c"almide_ui".as_ptr(), text.as_ptr()); }
    }
    #[cfg(not(target_os = "android"))]
    eprintln!("{s}");
}

pub fn event_len() -> i64 {
    STATE.with(|s| s.borrow().event_data.len() as i64)
}

pub fn event_read(ptr: i64, len: i64) -> i64 {
    STATE.with(|s| fill(&s.borrow().event_data, ptr, len))
}

pub fn platform() -> i64 {
    if cfg!(target_os = "ios") { 5 }
    else if cfg!(target_os = "android") { 6 }
    else if cfg!(target_os = "macos") { 2 }
    else if cfg!(target_os = "windows") { 3 }
    else { 4 }
}

pub fn set_cursor(kind: i64) {
    STATE.with(|s| s.borrow_mut().cursor = Some(kind));
}

pub fn set_title(ptr: i64, len: i64) {
    let t = string(ptr, len);
    STATE.with(|s| s.borrow_mut().title = Some(t));
}

pub fn open_url(ptr: i64, len: i64) {
    let u = string(ptr, len);
    STATE.with(|s| s.borrow_mut().open_urls.push(u));
}

pub fn asset_len(name_ptr: i64, name_len: i64) -> i64 {
    with_asset(&string(name_ptr, name_len), |d| d.map_or(-1, |d| d.len() as i64))
}

pub fn asset_read(name_ptr: i64, name_len: i64, dst_ptr: i64, dst_len: i64) -> i64 {
    with_asset(&string(name_ptr, name_len), |d| d.map_or(0, |d| fill(d, dst_ptr, dst_len)))
}

pub fn exit(code: i64) {
    STATE.with(|s| s.borrow_mut().exit_code = Some(code));
}

/// How the app was opened: a deep link / file argument (`ALMIDE_UI_LAUNCH`, or
/// the first command-line argument). The web host passes `location.search` +
/// `location.hash`.
fn launch() -> String {
    #[cfg(target_os = "android")]
    if let Some(app) = crate::host::android_app() {
        return almide_ui_platform::android_intent_data(app.vm_as_ptr(), app.activity_as_ptr()).unwrap_or_default();
    }
    std::env::var("ALMIDE_UI_LAUNCH").ok().or_else(|| std::env::args().nth(1)).unwrap_or_default()
}

pub fn launch_len() -> i64 { launch().len() as i64 }

pub fn launch_read(ptr: i64, len: i64) -> i64 { fill(launch().as_bytes(), ptr, len) }

/// The app's shareable location changed (web: the URL hash). Natively it is
/// remembered for "copy link".
pub fn set_location(ptr: i64, len: i64) {
    let l = string(ptr, len);
    STATE.with(|s| s.borrow_mut().location = Some(l));
}

thread_local! {
    static SCRIPT_NOTE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// The text that goes with a script step's answer (docs/abi.md §2.3).
pub fn script_note(ptr: i64, len: i64) {
    let s = string(ptr, len);
    SCRIPT_NOTE.with(|n| *n.borrow_mut() = s);
}

pub fn take_script_note() -> String { SCRIPT_NOTE.with(|n| std::mem::take(&mut *n.borrow_mut())) }

/// How a host that cannot wait for a key's answer answers it (docs/abi.md
/// §2.2). This host calls the dispatcher and waits, so it keeps nothing.
pub fn key_answers(_ptr: i64, _len: i64) {}

/// How a host that cannot wait answers events other than keys (docs/abi.md
/// §2.2). This host waits for every answer, so it keeps nothing.
pub fn event_answers(_ptr: i64, _len: i64) {}

/// The words a host shows when the app cannot (docs/abi.md §4.1): a web
/// page without WebGPU, a page whose app stopped. A native app's window is
/// the app itself, so this host keeps nothing.
pub fn host_texts(_ptr: i64, _len: i64) {}
