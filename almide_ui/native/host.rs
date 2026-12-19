//! The native host loop: owns the window (winit) or an offscreen target
//! (headless), turns platform events into `almide_ui.dispatch` calls
//! (docs/abi.md §2), and applies what the guest asked for in between
//! (frames, cursor, title, IME, clipboard).
//!
//! Headless mode — `ALMIDE_UI_HEADLESS=<out.png>` — renders without a window
//! and writes the final frame as a PNG; `ALMIDE_UI_SIZE=WxH`, `ALMIDE_UI_SCALE`
//! and `ALMIDE_UI_SCRIPT` ("click X Y; key 1 0; text abc; snap a.png") drive it
//! (the script runs in the app: almide_ui/src/script.almd).
//! This is what the pixel tests and the store screenshot generator use.

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::gpu::{self, GpuContext};

/// The guest dispatcher (`almide_ui.dispatch`), under its generated name. It is
/// an `effect fn` (host fills are effects), so it answers a `Result`; an `err`
/// stops the app, as it traps on wasm.
fn dispatch(kind: i64, a: i64, b: i64, x: f64, y: f64, z: f64, w: f64) -> i64 {
    crate::almide_rt_almide_0ui_0v0_dispatch(kind, a, b, x, y, z, w).into_event()
}

trait IntoEvent {
    fn into_event(self) -> i64;
}

impl IntoEvent for i64 {
    fn into_event(self) -> i64 {
        self
    }
}

impl<E: std::fmt::Display> IntoEvent for Result<i64, E> {
    fn into_event(self) -> i64 {
        match self {
            Ok(v) => v,
            Err(e) => panic!("almide_ui.dispatch: {e}"),
        }
    }
}

pub const EV_INIT: i64 = 1;
pub const EV_RESIZE: i64 = 2;
pub const EV_FRAME: i64 = 3;
pub const EV_POINTER: i64 = 4;
pub const EV_WHEEL: i64 = 5;
pub const EV_KEY: i64 = 6;
pub const EV_TEXT: i64 = 7;
pub const EV_FOCUS: i64 = 8;
pub const EV_LIFECYCLE: i64 = 9;
pub const EV_RESULT: i64 = 10;
pub const EV_APPEARANCE: i64 = 11;
pub const EV_A11Y: i64 = 12;
pub const EV_SCRIPT: i64 = 13;

/// Wake-ups for the windowed loop: async results, or AccessKit.
pub enum UserEvent {
    Wake,
    A11y(accesskit_winit::Event),
    /// Android's AccessKit adapter (TalkBack) asks for the tree / an action.
    #[cfg(target_os = "android")]
    AndroidA11yInit,
    #[cfg(target_os = "android")]
    AndroidA11yAction(accesskit::ActionRequest),
}

#[cfg(target_os = "android")]
struct AndroidActivation(winit::event_loop::EventLoopProxy<UserEvent>);
#[cfg(target_os = "android")]
impl accesskit::ActivationHandler for AndroidActivation {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        let _ = self.0.send_event(UserEvent::AndroidA11yInit);
        None
    }
}
#[cfg(target_os = "android")]
struct AndroidActions(winit::event_loop::EventLoopProxy<UserEvent>);
#[cfg(target_os = "android")]
impl accesskit::ActionHandler for AndroidActions {
    fn do_action(&mut self, r: accesskit::ActionRequest) { let _ = self.0.send_event(UserEvent::AndroidA11yAction(r)); }
}

impl From<accesskit_winit::Event> for UserEvent {
    fn from(e: accesskit_winit::Event) -> Self { UserEvent::A11y(e) }
}

// ── Android entry ──
//
// The app is a cdylib loaded by NativeActivity, which calls `android_main`
// on its own thread. almide renames the program's `main` in a cdylib; this
// runs it, and the program's `almide_ui.run` enters the host loop below.

#[cfg(target_os = "android")]
pub use winit::platform::android::activity::AndroidApp;

#[cfg(target_os = "android")]
static ANDROID_APP: std::sync::OnceLock<AndroidApp> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
pub fn android_app() -> Option<&'static AndroidApp> { ANDROID_APP.get() }

/// `log` records (wgpu, winit) to logcat: warnings and errors.
#[cfg(target_os = "android")]
struct Logcat;

#[cfg(target_os = "android")]
impl log::Log for Logcat {
    fn enabled(&self, m: &log::Metadata) -> bool { m.level() <= log::Level::Warn }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            crate::sys::log_line(&format!("{} {}: {}", r.level(), r.target(), r.args()));
        }
    }
    fn flush(&self) {}
}

/// stdout / stderr (println, runtime errors) go nowhere on Android: pipe them
/// into logcat line by line.
#[cfg(target_os = "android")]
fn redirect_stdio_to_logcat() {
    use std::io::BufRead;
    use std::os::fd::FromRawFd;
    extern "C" {
        fn pipe(fds: *mut i32) -> i32;
        fn dup2(old: i32, new: i32) -> i32;
    }
    let mut fds = [0i32; 2];
    if unsafe { pipe(fds.as_mut_ptr()) } != 0 { return }
    unsafe { dup2(fds[1], 1); dup2(fds[1], 2); }
    let read = unsafe { std::fs::File::from_raw_fd(fds[0]) };
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(read).lines().map_while(Result::ok) {
            crate::sys::log_line(&line);
        }
    });
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: AndroidApp) {
    std::panic::set_hook(Box::new(|info| crate::sys::log_line(&format!("panic: {info}"))));
    redirect_stdio_to_logcat();
    let _ = log::set_logger(&Logcat).map(|()| log::set_max_level(log::LevelFilter::Warn));
    let _ = ANDROID_APP.set(app);
    crate::__almide_unused_main();
}

pub fn run() {
    match std::env::var("ALMIDE_UI_HEADLESS") {
        Ok(out) => run_headless(&out),
        Err(_) => run_windowed(),
    }
}

/// Call into the guest with `ctx` current.
fn call(ctx: &Rc<RefCell<GpuContext>>, kind: i64, a: i64, b: i64, x: f64, y: f64, z: f64, w: f64) -> i64 {
    gpu::enter(ctx, || dispatch(kind, a, b, x, y, z, w))
}

/// Hand every queued async result to the guest as event 10.
fn deliver_results(ctx: &Rc<RefCell<GpuContext>>) -> bool {
    let results = crate::sys::take_results();
    let any = !results.is_empty();
    for (id, status, body) in results {
        crate::sys::set_event_data(&body);
        call(ctx, EV_RESULT, id, status, 0.0, 0.0, 0.0, 0.0);
    }
    crate::sys::set_event_data(&[]);
    any
}

/// Headless: deliver results until no async work is in flight (or timeout).
fn wait_idle(ctx: &Rc<RefCell<GpuContext>>, t: &mut f64, timeout_s: f64) {
    let start = std::time::Instant::now();
    loop {
        deliver_results(ctx);
        settle(ctx, t);
        if crate::sys::in_flight() == 0 && !deliver_results(ctx) { break; }
        if start.elapsed().as_secs_f64() > timeout_s {
            eprintln!("almdui: wait timed out with {} request(s) in flight", crate::sys::in_flight());
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn text_event(ctx: &Rc<RefCell<GpuContext>>, kind: i64, text: &str, cursor: i64) -> i64 {
    crate::sys::set_event_data(text.as_bytes());
    let r = call(ctx, EV_TEXT, kind, cursor, 0.0, 0.0, 0.0, 0.0);
    crate::sys::set_event_data(&[]);
    r
}

// ── Headless ─────────────────────────────────────────────────────────────

fn parse_size(s: &str) -> (f64, f64) {
    let mut it = s.split('x').map(|p| p.trim().parse::<f64>().unwrap_or(0.0));
    let w = it.next().unwrap_or(800.0);
    let h = it.next().unwrap_or(600.0);
    (if w > 0.0 { w } else { 800.0 }, if h > 0.0 { h } else { 600.0 })
}

fn settle(ctx: &Rc<RefCell<GpuContext>>, t: &mut f64) {
    // Headless time is virtual (frame times advance 16 ms): a timer fires at
    // once and the clock jumps to its due time, so debounces resolve without
    // waiting — the web host's settle() does the same.
    crate::sys::STATE.with(|s| {
        let now = crate::sys::now_ms();
        let mut s = s.borrow_mut();
        if let Some(due) = s.frame_deadline.take() {
            s.frame_requested = true;
            *t += (due - now).max(0.0);
        }
    });
    crate::file::perform(false);
    deliver_results(ctx);
    // Render until the guest stops asking for frames (bounded: animations).
    for _ in 0..8 {
        crate::sys::STATE.with(|s| {
            let now = crate::sys::now_ms();
            let mut s = s.borrow_mut();
            if let Some(due) = s.frame_deadline.take() {
                s.frame_requested = true;
                *t += (due - now).max(0.0);
            }
        });
        let wanted = crate::sys::take_frame_request();
        let again = call(ctx, EV_FRAME, 0, 0, *t, 0.0, 0.0, 0.0) == 1;
        *t += 16.0;
        if !wanted && !again {
            break;
        }
    }
    crate::a11y::dump_if_requested();
}

fn snapshot(ctx: &Rc<RefCell<GpuContext>>, path: &str) {
    let Some((w, h, rgba)) = ctx.borrow_mut().read_offscreen_rgba() else {
        eprintln!("almdui: headless snapshot unavailable (no GPU)");
        std::process::exit(2);
    };
    let file = std::fs::File::create(path).unwrap_or_else(|e| panic!("almdui: cannot write {path}: {e}"));
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(&rgba).expect("png data");
    eprintln!("almdui: wrote {path} ({w}x{h})");
}

fn run_headless(out: &str) {
    let (w, h) = parse_size(&std::env::var("ALMIDE_UI_SIZE").unwrap_or_else(|_| "800x600".into()));
    let scale: f64 = std::env::var("ALMIDE_UI_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let ctx = Rc::new(RefCell::new(GpuContext::new()));
    ctx.borrow_mut().set_offscreen((w * scale).ceil() as u32, (h * scale).ceil() as u32);
    let mut t = 0.0;
    let test = std::env::var("ALMIDE_UI_TEST").ok();
    // a test finds views by their accessible labels: build the tree
    if test.is_some() { crate::a11y::ACTIVE.with(|a| a.set(true)); }
    call(&ctx, EV_INIT, 0, 0, w, h, scale, 0.0);
    settle(&ctx, &mut t);
    let is_test = test.is_some();
    let code = match test {
        Some(file) => match std::fs::read_to_string(&file) {
            Ok(src) => run_script(&ctx, &mut t, &src, false, &file, out, (w, h)),
            Err(e) => { eprintln!("almdui test: cannot read {file}: {e}"); 2 }
        },
        None => run_script(&ctx, &mut t, &std::env::var("ALMIDE_UI_SCRIPT").unwrap_or_default(), true, "", out, (w, h)),
    };
    if is_test || code != 0 { std::process::exit(code); }
}

// ── Tests and scripts ───────────────────────────────────────────────────
//
// An app test (tests/<name>.test, `almdui test`) or a headless script
// (ALMIDE_UI_SCRIPT, "click X Y; key 1 0; text abc; snap a.png") runs in
// the app: almide_ui/src/script.almd reads it and takes each step, and
// answers with what only the host can do (docs/abi.md §2.3).

const SCRIPT_DONE: i64 = 0;
const SCRIPT_FAILED: i64 = 1;
const SCRIPT_NEXT: i64 = 2;
const SCRIPT_FRAMES: i64 = 3;
const SCRIPT_IDLE: i64 = 4;
const SCRIPT_REALTIME: i64 = 5;
const SCRIPT_SHOT: i64 = 6;
const SCRIPT_BENCH: i64 = 7;

/// Returns the exit code: 0 when every step passed.
fn run_script(ctx: &Rc<RefCell<GpuContext>>, t: &mut f64, text: &str, script: bool, file: &str, out: &str, size: (f64, f64)) -> i32 {
    crate::sys::set_event_data(text.as_bytes());
    call(ctx, EV_SCRIPT, if script { 1 } else { 0 }, 0, 0.0, 0.0, 0.0, 0.0);
    crate::sys::set_event_data(&[]);
    let dir = std::path::Path::new(out).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    loop {
        let r = call(ctx, EV_SCRIPT, 2, 0, 0.0, 0.0, 0.0, 0.0);
        let (action, param) = (r % 16, r / 16);
        let note = crate::sys::take_script_note();
        match action {
            SCRIPT_DONE => {
                if script { wait_idle(ctx, t, 120.0); } else { settle(ctx, t); }
                snapshot(ctx, out);
                if !script { println!("ok   {file}: {param} steps"); }
                return 0;
            }
            SCRIPT_FAILED => {
                println!("FAIL {file}:{note}");
                settle(ctx, t);
                snapshot(ctx, out);
                return 1;
            }
            SCRIPT_NEXT => settle(ctx, t),
            SCRIPT_FRAMES => {
                let end = *t + param as f64;
                while *t < end { call(ctx, EV_FRAME, 0, 0, *t, 0.0, 0.0, 0.0); *t += 16.0; }
                settle(ctx, t);
            }
            SCRIPT_IDLE => wait_idle(ctx, t, param as f64),
            // the runtime times a long press by the clock, not frames
            SCRIPT_REALTIME => {
                let start = std::time::Instant::now();
                while start.elapsed() < std::time::Duration::from_millis(param as u64) {
                    call(ctx, EV_FRAME, 0, 0, *t, 0.0, 0.0, 0.0);
                    *t += 16.0;
                    std::thread::sleep(std::time::Duration::from_millis(16));
                }
                // a frame after the wait, which a slow machine (CI) might not otherwise get
                call(ctx, EV_FRAME, 0, 0, *t, 0.0, 0.0, 0.0);
                *t += 16.0;
            }
            SCRIPT_SHOT => {
                settle(ctx, t);
                let path = if script { std::path::PathBuf::from(&note) } else { dir.join(&note) };
                snapshot(ctx, &path.to_string_lossy());
            }
            // Scroll by `dy` and render, `count` times; report frame times.
            SCRIPT_BENCH => {
                let nums: Vec<f64> = note.split_whitespace().filter_map(|n| n.parse().ok()).collect();
                let count = (nums.first().copied().unwrap_or(0.0) as usize).max(1);
                let dy = nums.get(1).copied().unwrap_or(37.0);
                let mut times = Vec::with_capacity(count);
                for _ in 0..count {
                    let t0 = std::time::Instant::now();
                    call(ctx, EV_WHEEL, 0, 1, size.0 * 0.5, size.1 * 0.5, 0.0, dy);
                    call(ctx, EV_FRAME, 0, 0, *t, 0.0, 0.0, 0.0);
                    if let Some(sh) = gpu::shared() { let _ = sh.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }); }
                    times.push(t0.elapsed().as_secs_f64() * 1000.0);
                    *t += 16.0;
                }
                times.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let avg = times.iter().sum::<f64>() / times.len() as f64;
                let p95 = times[(times.len() * 95 / 100).min(times.len() - 1)];
                println!("bench: frames={} avg_ms={:.3} p95_ms={:.3} max_ms={:.3}", times.len(), avg, p95, times[times.len() - 1]);
                settle(ctx, t);
            }
            _ => { eprintln!("almdui: unknown script answer {r}"); return 2; }
        }
    }
}

// ── Windowed ─────────────────────────────────────────────────────────────

use winit::application::ApplicationHandler;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, Window, WindowId};

struct Windowed {
    window: Option<Arc<Window>>,
    a11y: Option<accesskit_winit::Adapter>,
    #[cfg(target_os = "android")]
    android_a11y: Option<almide_ui_platform::AndroidA11y>,
    proxy: winit::event_loop::EventLoopProxy<UserEvent>,
    title: String,
    ctx: Rc<RefCell<GpuContext>>,
    scale: f64,
    mods: ModifiersState,
    cursor: (f64, f64),
    buttons: i64,
    animating: bool,
    clipboard: Option<almide_ui_platform::Clipboard>,
    /// Touch pointer ids: slot i holds the finger of pointer id i + 1.
    touches: Vec<Option<u64>>,
    dark: bool,
    insets: (f64, f64, f64, f64, f64),
    /// Mobile: re-read the insets often until then (ms), while the keyboard
    /// animates, and now and then while it may be up (Android's Back and
    /// iOS's dismiss key close it without telling the app).
    kb_poll_until: f64,
    ime_on: bool,
}

/// The surface covers the whole window. On iOS `inner_size` is the safe
/// area, so the full size is `outer_size` there.
fn surface_size(w: &Window) -> winit::dpi::PhysicalSize<u32> {
    if cfg!(target_os = "ios") { w.outer_size() } else { w.inner_size() }
}

/// Safe-area insets in logical px (top, right, bottom, left): the parts of
/// the surface under the notch, system bars, home indicator or keyboard; and
/// the on-screen keyboard's height (0 when it is hidden).
fn safe_insets(w: &Window, scale: f64) -> (f64, f64, f64, f64, f64) {
    let full = surface_size(w);
    let (fw, fh) = (full.width as f64, full.height as f64);
    #[cfg(target_os = "ios")]
    let (x, y, iw, ih) = {
        let o = w.outer_position().unwrap_or_default();
        let i = w.inner_position().unwrap_or_default();
        let s = w.inner_size();
        ((i.x - o.x) as f64, (i.y - o.y) as f64, s.width as f64, s.height as f64)
    };
    #[cfg(target_os = "android")]
    let (x, y, iw, ih, kb) = match android_app().and_then(|a| almide_ui_platform::android_insets(a.vm_as_ptr(), a.activity_as_ptr())) {
        Some([l, t, r, b, k]) => (l as f64, t as f64, fw - (l + r) as f64, fh - (t + b) as f64, k as f64 / scale),
        None => (0.0, 0.0, fw, fh, 0.0),
    };
    #[cfg(target_os = "ios")]
    let kb = almide_ui_platform::ios_keyboard_height();
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let (x, y, iw, ih, kb) = (0.0, 0.0, fw, fh, 0.0);
    if iw <= 0.0 || ih <= 0.0 {
        return (0.0, 0.0, 0.0, 0.0, kb);
    }
    let c = |v: f64| (v / scale).max(0.0);
    let bottom = c(fh - y - ih);
    // iOS: the on-screen keyboard (points = logical px) covers the bottom
    #[cfg(target_os = "ios")]
    let bottom = bottom.max(kb);
    (c(y), c(fw - x - iw), bottom, c(x), kb)
}

fn mods_bits(m: ModifiersState) -> i64 {
    (m.shift_key() as i64) | ((m.control_key() as i64) << 1) | ((m.alt_key() as i64) << 2) | ((m.super_key() as i64) << 3)
}

/// docs/abi.md §2.2 key codes: named keys, and 1000 + the character for
/// keys that type one. What a key means is Almide UI's to decide.
fn key_code(key: &Key) -> Option<i64> {
    Some(match key {
        Key::Named(NamedKey::Enter) => 1,
        Key::Named(NamedKey::Tab) => 2,
        Key::Named(NamedKey::Backspace) => 3,
        Key::Named(NamedKey::Delete) => 4,
        Key::Named(NamedKey::Escape) => 5,
        Key::Named(NamedKey::ArrowLeft) => 10,
        Key::Named(NamedKey::ArrowRight) => 11,
        Key::Named(NamedKey::ArrowUp) => 12,
        Key::Named(NamedKey::ArrowDown) => 13,
        Key::Named(NamedKey::Home) => 14,
        Key::Named(NamedKey::End) => 15,
        Key::Named(NamedKey::PageUp) => 16,
        Key::Named(NamedKey::PageDown) => 17,
        Key::Named(NamedKey::Space) => 60,
        Key::Named(NamedKey::F1) => 40,
        Key::Named(NamedKey::F2) => 41,
        Key::Named(NamedKey::F3) => 42,
        Key::Named(NamedKey::F4) => 43,
        Key::Named(NamedKey::F5) => 44,
        Key::Named(NamedKey::F6) => 45,
        Key::Named(NamedKey::F7) => 46,
        Key::Named(NamedKey::F8) => 47,
        Key::Named(NamedKey::F9) => 48,
        Key::Named(NamedKey::F10) => 49,
        Key::Named(NamedKey::F11) => 50,
        Key::Named(NamedKey::F12) => 51,
        Key::Named(NamedKey::ContextMenu) => 61,
        Key::Named(NamedKey::BrowserBack) | Key::Named(NamedKey::GoBack) => 62,
        // a key that types one character: 1000 + the character the layout gives
        Key::Character(c) => {
            let mut it = c.chars();
            match (it.next(), it.next()) {
                (Some(' '), None) => 60,
                (Some(ch), None) => 1000 + ch as i64,
                _ => return None,
            }
        }
        _ => return None,
    })
}

/// Android reports Enter / Tab / Backspace as their control characters.
fn normalize_key(key: &Key) -> Key {
    match key {
        Key::Character(c) if c == "\n" || c == "\r" => Key::Named(NamedKey::Enter),
        Key::Character(c) if c == "\t" => Key::Named(NamedKey::Tab),
        Key::Character(c) if c == "\u{8}" => Key::Named(NamedKey::Backspace),
        Key::Character(c) if c == "\u{7f}" => Key::Named(NamedKey::Delete),
        k => k.clone(),
    }
}

fn cursor_icon(kind: i64) -> CursorIcon {
    match kind {
        1 => CursorIcon::Text,
        2 => CursorIcon::Pointer,
        3 => CursorIcon::Grab,
        4 => CursorIcon::EwResize,
        5 => CursorIcon::NsResize,
        _ => CursorIcon::Default,
    }
}

impl Windowed {
    /// Give AccessKit the latest committed tree (when it is listening).
    fn push_a11y(&mut self, force: bool) {
        if !(crate::a11y::take_changed() || force) { return }
        crate::a11y::log_if_requested(self.scale);
        let scale = self.scale;
        let title = self.title.clone();
        if let Some(a) = self.a11y.as_mut() { a.update_if_active(|| crate::a11y::tree_update(scale, &title)); }
        #[cfg(target_os = "android")]
        if let Some(a) = self.android_a11y.as_mut() { a.update_if_active(|| crate::a11y::tree_update(scale, &title)); }
    }

    fn call(&self, kind: i64, a: i64, b: i64, x: f64, y: f64, z: f64, w: f64) -> i64 {
        call(&self.ctx, kind, a, b, x, y, z, w)
    }

    /// Event 11: theme, display preferences and safe-area insets, when either changed (or `force`).
    fn send_appearance(&mut self, force: bool) {
        let Some(w) = self.window.clone() else { return };
        let insets = safe_insets(&w, self.scale);
        // Android: winit reports no theme; the configuration's night mode is it.
        #[cfg(target_os = "android")]
        let force = {
            use winit::platform::android::activity::ndk::configuration::UiModeNight;
            let dark = android_app().is_some_and(|a| a.config().ui_mode_night() == UiModeNight::Yes);
            let changed = dark != self.dark;
            self.dark = dark;
            force || changed
        };
        if insets != self.insets || force {
            #[cfg(target_os = "android")]
            if insets != self.insets && crate::sys::test_flag("A11Y") {
                crate::sys::log_line(&format!("insets {:?} ime_on {}", insets, self.ime_on));
            }
            self.insets = insets;
            let (t, r, b, l, kb) = insets;
            // a: dark, + 2 × the keyboard's height
            self.call(EV_APPEARANCE, self.dark as i64 | (kb.round() as i64) << 1, platform_prefs(), t, r, b, l);
        }
    }

    /// Size the surface to the window and tell the guest.
    fn resize(&mut self) {
        let Some(w) = self.window.clone() else { return };
        let size = surface_size(&w);
        self.ctx.borrow_mut().resize_surface(size.width, size.height);
        let l = size.to_logical::<f64>(self.scale);
        self.call(EV_RESIZE, 0, 0, l.width, l.height, self.scale, 0.0);
        self.send_appearance(false);
    }

    /// A pointer id (>= 1) for a finger, allocated on touch start.
    fn touch_id(&mut self, finger: u64, start: bool) -> Option<i64> {
        if let Some(i) = self.touches.iter().position(|t| *t == Some(finger)) {
            return Some(i as i64 + 1);
        }
        if !start { return None }
        let i = match self.touches.iter().position(Option::is_none) {
            Some(i) => { self.touches[i] = Some(finger); i }
            None => { self.touches.push(Some(finger)); self.touches.len() - 1 }
        };
        Some(i as i64 + 1)
    }

    /// Apply what the guest requested during the last call(s).
    fn apply_requests(&mut self) {
        let Some(window) = self.window.clone() else { return };
        let (cursor, title) = crate::sys::STATE.with(|s| {
            let mut s = s.borrow_mut();
            (s.cursor.take(), s.title.take())
        });
        if let Some(c) = cursor {
            window.set_cursor(cursor_icon(c));
        }
        if let Some(t) = title {
            window.set_title(&t);
        }
        if let Some(req) = crate::text_input::take_change() {
            window.set_ime_allowed(req.active);
            self.kb_poll_until = crate::sys::now_ms() + 1000.0;
            self.ime_on = req.active;
            #[cfg(target_os = "android")]
            if crate::sys::test_flag("A11Y") { crate::sys::log_line(&format!("ime request active {}", req.active)); }
            if req.active {
                let (x, y, w, h) = req.rect;
                window.set_ime_cursor_area(
                    winit::dpi::LogicalPosition::new(x, y),
                    winit::dpi::LogicalSize::new(w.max(1.0), h.max(1.0)),
                );
            }
        }
        crate::file::perform(true);
        // clipboard_paste: the clipboard's text as a paste (docs/abi.md §4.5)
        if crate::clipboard::take_paste() {
            if let Some(text) = self.clipboard.as_mut().and_then(|c| c.get_text()) {
                text_event(&self.ctx, 3, &text, 0);
            }
        }
        if let Some(text) = crate::clipboard::take_write() {
            if let Some(cb) = self.clipboard.as_mut() {
                cb.set_text(text);
            }
        }
        if crate::sys::take_frame_request() || self.animating {
            window.request_redraw();
        }
    }
}

impl ApplicationHandler<UserEvent> for Windowed {
    /// Async results arrived (sys::post_result woke the loop), or AccessKit
    /// asked for the tree / an action.
    fn user_event(&mut self, _el: &ActiveEventLoop, ev: UserEvent) {
        match ev {
            UserEvent::Wake => { deliver_results(&self.ctx); }
            UserEvent::A11y(e) => match e.window_event {
                accesskit_winit::WindowEvent::InitialTreeRequested => {
                    crate::a11y::set_active(true);
                    // render once so Almide UI builds the tree (marked dirty first: a frame
                    // with nothing changed builds none), then hand it over
                    self.call(EV_LIFECYCLE, 1, 0, 0.0, 0.0, 0.0, 0.0);
                    self.call(EV_FRAME, 0, 0, crate::sys::now_ms(), 0.0, 0.0, 0.0);
                    self.push_a11y(true);
                }
                accesskit_winit::WindowEvent::ActionRequested(req) => {
                    if let Some(code) = crate::a11y::action_code(req.action) {
                        self.call(EV_A11Y, req.target_node.0 as i64, code, 0.0, 0.0, 0.0, 0.0);
                    }
                }
                accesskit_winit::WindowEvent::AccessibilityDeactivated => crate::a11y::set_active(false),
            },
            #[cfg(target_os = "android")]
            UserEvent::AndroidA11yInit => {
                crate::a11y::set_active(true);
                // render once so Almide UI builds the tree (marked dirty first: a frame
                // with nothing changed builds none), then hand it over
                self.call(EV_LIFECYCLE, 1, 0, 0.0, 0.0, 0.0, 0.0);
                self.call(EV_FRAME, 0, 0, crate::sys::now_ms(), 0.0, 0.0, 0.0);
                self.push_a11y(true);
            }
            #[cfg(target_os = "android")]
            UserEvent::AndroidA11yAction(req) => {
                if let Some(code) = crate::a11y::action_code(req.action) {
                    self.call(EV_A11Y, req.target_node.0 as i64, code, 0.0, 0.0, 0.0, 0.0);
                }
            }
        }
        self.apply_requests();
    }

    fn resumed(&mut self, el: &ActiveEventLoop) {
        let first = self.window.is_none();
        if first {
            // the app's name (baked in by tools/build_native.sh): the window
            // title, and what screen readers call the app
            let title = std::env::var("ALMIDE_UI_TITLE").ok()
                .or_else(|| option_env!("ALMIDE_UI_APP_NAME").map(String::from))
                .unwrap_or_else(|| "almide_ui".into());
            self.title = title.clone();
            // AccessKit must attach before the window is first shown.
            let mut attrs = Window::default_attributes().with_title(title).with_visible(false);
            if cfg!(not(any(target_os = "android", target_os = "ios"))) {
                attrs = attrs.with_inner_size(winit::dpi::LogicalSize::new(1100.0, 760.0));
            }
            let window = Arc::new(el.create_window(attrs).expect("create window"));
            #[cfg(target_os = "ios")]
            almide_ui_platform::watch_ios_keyboard();
            self.a11y = Some(accesskit_winit::Adapter::with_event_loop_proxy(el, &window, self.proxy.clone()));
            #[cfg(target_os = "android")]
            {
                self.android_a11y = almide_ui_platform::AndroidA11y::new(AndroidActivation(self.proxy.clone()), AndroidActions(self.proxy.clone()));
            }
            window.set_visible(true);
            self.dark = matches!(window.theme(), Some(winit::window::Theme::Dark));
            self.window = Some(window);
        }
        let window = self.window.clone().unwrap();
        // Mobile drops the surface while suspended (the native window is
        // gone); make one for the current window.
        if !self.ctx.borrow().has_surface() {
            let existing = if gpu::shared_ready() { gpu::shared() } else { None };
            let surface = match existing {
                Some(sh) => sh.instance.create_surface(window.clone()).expect("create surface"),
                None => {
                    // Android: one backend per instance — a Vulkan and a GL
                    // surface cannot share the native window (EGL BadAlloc).
                    let order = if cfg!(target_os = "android") {
                        vec![wgpu::Backends::VULKAN, wgpu::Backends::GL]
                    } else {
                        vec![wgpu::Backends::all()]
                    };
                    let mut made = None;
                    for backends in order {
                        // GL (EGL) needs the display at instance creation.
                        let mut desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(el.owned_display_handle()));
                        desc.backends = backends;
                        let desc = desc.with_env();
                        let instance = wgpu::Instance::new(desc);
                        let Ok(surface) = instance.create_surface(window.clone()) else { continue };
                        if gpu::try_init_shared(instance, &surface) {
                            made = Some(surface);
                            break;
                        }
                    }
                    match made {
                        Some(s) => s,
                        None => {
                            crate::sys::log_line("almdui: no GPU adapter can present to this window");
                            return;
                        }
                    }
                }
            };
            if first && cfg!(any(target_os = "android", target_os = "ios")) {
                if let Some(sh) = gpu::shared() {
                    let i = sh.adapter.get_info();
                    crate::sys::log_line(&format!("almdui: GPU {} ({:?})", i.name, i.backend));
                }
            }
            let size = surface_size(&window);
            self.scale = window.scale_factor();
            self.ctx.borrow_mut().attach_surface(surface, size.width, size.height);
        }
        if first {
            let l = surface_size(&window).to_logical::<f64>(self.scale);
            self.call(EV_INIT, 0, 0, l.width, l.height, self.scale, 0.0);
            self.send_appearance(true);
        } else {
            self.call(EV_LIFECYCLE, 1, 0, 0.0, 0.0, 0.0, 0.0);
            self.resize();
        }
        self.apply_requests();
        window.request_redraw();
    }

    fn suspended(&mut self, _el: &ActiveEventLoop) {
        self.call(EV_LIFECYCLE, 0, 0, 0.0, 0.0, 0.0, 0.0);
        if cfg!(any(target_os = "android", target_os = "ios")) {
            self.ctx.borrow_mut().detach_surface();
        }
    }

    fn memory_warning(&mut self, _el: &ActiveEventLoop) {
        self.call(EV_LIFECYCLE, 2, 0, 0.0, 0.0, 0.0, 0.0);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let (Some(a), Some(w)) = (self.a11y.as_mut(), self.window.as_ref()) { a.process_event(w, &event); }
        match event {
            WindowEvent::CloseRequested => {
                self.call(EV_LIFECYCLE, 3, 0, 0.0, 0.0, 0.0, 0.0);
                el.exit();
                return;
            }
            WindowEvent::Resized(_) => self.resize(),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale = scale_factor;
                self.resize();
            }
            WindowEvent::Touch(t) => {
                use winit::event::TouchPhase;
                let start = t.phase == TouchPhase::Started;
                if let Some(id) = self.touch_id(t.id, start) {
                    let l = t.location.to_logical::<f64>(self.scale);
                    let (phase, buttons) = match t.phase {
                        TouchPhase::Started => (0, 1.0),
                        TouchPhase::Moved => (1, 1.0),
                        TouchPhase::Ended => (2, 0.0),
                        TouchPhase::Cancelled => (3, 0.0),
                    };
                    if phase >= 2 {
                        self.touches[id as usize - 1] = None;
                    }
                    self.call(EV_POINTER, phase, id, l.x, l.y, buttons, 0.0);
                }
            }
            WindowEvent::RedrawRequested => {
                let t = crate::sys::now_ms();
                // The soft keyboard and system bars move without a resize.
                if cfg!(target_os = "android") { self.send_appearance(false); }
                self.animating = self.call(EV_FRAME, 0, 0, t, 0.0, 0.0, 0.0) == 1;
                self.push_a11y(false);
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::CursorMoved { position, .. } => {
                let l = position.to_logical::<f64>(self.scale);
                self.cursor = (l.x, l.y);
                self.call(EV_POINTER, 1, 0, l.x, l.y, self.buttons as f64, mods_bits(self.mods) as f64);
            }
            WindowEvent::CursorLeft { .. } => {
                self.call(EV_POINTER, 5, 0, self.cursor.0, self.cursor.1, 0.0, 0.0);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let bit = match button { MouseButton::Left => 1, MouseButton::Right => 2, MouseButton::Middle => 4, _ => 0 };
                let phase = if state == ElementState::Pressed { self.buttons |= bit; 0 } else { self.buttons &= !bit; 2 };
                self.call(EV_POINTER, phase, 0, self.cursor.0, self.cursor.1, self.buttons as f64, mods_bits(self.mods) as f64);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (unit, dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (0, -x as f64, -y as f64),
                    MouseScrollDelta::PixelDelta(p) => {
                        let l = p.to_logical::<f64>(self.scale);
                        (1, -l.x, -l.y)
                    }
                };
                self.call(EV_WHEEL, mods_bits(self.mods), unit, self.cursor.0, self.cursor.1, dx, dy);
            }
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } => {
                let phase = match (event.state, event.repeat) {
                    (ElementState::Released, _) => 1,
                    (ElementState::Pressed, true) => 2,
                    _ => 0,
                };
                // the key, then (unless the app handled the key) the text it types
                let mut handled = false;
                if let Some(code) = key_code(&normalize_key(&event.logical_key)) {
                    handled = self.call(EV_KEY, phase, code, mods_bits(self.mods) as f64, 0.0, 0.0, 0.0) == 1;
                }
                if !handled && phase != 1 {
                    if let Some(text) = event.text.as_ref() {
                        let t = text.as_str();
                        if !t.is_empty() && !t.chars().all(|c| c.is_control()) {
                            text_event(&self.ctx, 0, t, 0);
                        }
                    }
                }
            }
            WindowEvent::Ime(ime) => match ime {
                Ime::Preedit(text, cursor) => {
                    if text.is_empty() {
                        text_event(&self.ctx, 2, "", 0);
                    } else {
                        text_event(&self.ctx, 1, &text, cursor.map_or(text.len(), |c| c.1) as i64);
                    }
                }
                Ime::Commit(text) => {
                    text_event(&self.ctx, 0, &text, 0);
                }
                _ => {}
            },
            WindowEvent::Focused(f) => {
                self.call(EV_FOCUS, f as i64, 0, 0.0, 0.0, 0.0, 0.0);
            }
            WindowEvent::ThemeChanged(theme) => {
                self.dark = matches!(theme, winit::window::Theme::Dark);
                self.send_appearance(true);
            }
            _ => {}
        }
        self.apply_requests();
        if let Some(code) = crate::sys::STATE.with(|s| s.borrow().exit_code) {
            std::process::exit(code as i32);
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        // Smoke tests: ALMIDE_UI_EXIT_AFTER_MS ends a windowed run cleanly.
        if let Some(ms) = std::env::var("ALMIDE_UI_EXIT_AFTER_MS").ok().and_then(|v| v.parse::<f64>().ok()) {
            if crate::sys::now_ms() >= ms { el.exit(); return; }
            el.set_control_flow(ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(50)));
            self.apply_requests();
            return;
        }
        let deadline = crate::sys::due_deadline();
        self.apply_requests();
        // Mobile: the keyboard moves in and out without a resize
        if cfg!(any(target_os = "ios", target_os = "android")) && (self.ime_on || crate::sys::now_ms() < self.kb_poll_until) {
            let before = self.insets;
            self.send_appearance(false);
            if self.insets != before {
                self.kb_poll_until = crate::sys::now_ms() + 1000.0;
                if let Some(w) = &self.window { w.request_redraw(); }
            }
            let fast = crate::sys::now_ms() < self.kb_poll_until;
            let step = std::time::Duration::from_millis(if fast { 30 } else { 250 });
            let wake = std::time::Instant::now() + step;
            let wake = match deadline {
                Some(at) => wake.min(std::time::Instant::now() + std::time::Duration::from_secs_f64(((at - crate::sys::now_ms()) / 1000.0).max(0.0))),
                None => wake,
            };
            el.set_control_flow(ControlFlow::WaitUntil(wake));
            return;
        }
        match deadline {
            Some(at) => {
                let wait = std::time::Duration::from_secs_f64(((at - crate::sys::now_ms()) / 1000.0).max(0.0));
                el.set_control_flow(ControlFlow::WaitUntil(std::time::Instant::now() + wait));
            }
            None => el.set_control_flow(ControlFlow::Wait),
        }
    }
}

fn run_windowed() {
    let mut builder = EventLoop::<UserEvent>::with_user_event();
    #[cfg(target_os = "android")]
    {
        use winit::platform::android::EventLoopBuilderExtAndroid;
        if let Some(app) = android_app() {
            builder.with_android_app(app.clone());
            almide_ui_platform::android_init(app.vm_as_ptr(), app.activity_as_ptr());
        }
    }
    let event_loop = builder.build().expect("event loop");
    let proxy = event_loop.create_proxy();
    let waker = proxy.clone();
    crate::sys::set_waker(Box::new(move || { let _ = waker.send_event(UserEvent::Wake); }));
    let mut app = Windowed {
        window: None,
        a11y: None,
        #[cfg(target_os = "android")]
        android_a11y: None,
        proxy,
        title: String::new(),
        ctx: Rc::new(RefCell::new(GpuContext::new())),
        scale: 1.0,
        mods: ModifiersState::empty(),
        cursor: (0.0, 0.0),
        buttons: 0,
        animating: false,
        clipboard: almide_ui_platform::Clipboard::new(),
        touches: Vec::new(),
        dark: false,
        insets: (0.0, 0.0, 0.0, 0.0, 0.0),
        kb_poll_until: 0.0,
        ime_on: false,
    };
    event_loop.run_app(&mut app).expect("event loop");
}

/// The user's display preferences for event 11's `b` (see
/// almide_ui_platform's android_prefs / ios_prefs / desktop_prefs);
/// `ALMIDE_UI_PREFS` overrides them.
fn platform_prefs() -> i64 {
    if let Some(v) = std::env::var("ALMIDE_UI_PREFS").ok().and_then(|v| v.parse().ok()) {
        return v;
    }
    #[cfg(target_os = "android")]
    if let Some(a) = android_app() {
        return almide_ui_platform::android_prefs(a.vm_as_ptr(), a.activity_as_ptr());
    }
    #[cfg(target_os = "android")]
    return 0;
    #[cfg(target_os = "ios")]
    return almide_ui_platform::ios_prefs();
    // desktop: read at most every 2 s (Linux asks gsettings)
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use std::sync::Mutex;
        static CACHE: Mutex<Option<(std::time::Instant, i64)>> = Mutex::new(None);
        let mut c = CACHE.lock().unwrap();
        match *c {
            Some((at, v)) if at.elapsed() < std::time::Duration::from_secs(2) => v,
            _ => {
                let v = almide_ui_platform::desktop_prefs();
                *c = Some((std::time::Instant::now(), v));
                v
            }
        }
    }
}
