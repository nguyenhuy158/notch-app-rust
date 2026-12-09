pub(crate) mod popover;
pub(crate) mod tab;
mod stats;
mod codex;
mod panel;
#[path = "../../shared/claude_usage.rs"]
mod store;

use crate::gtk::*;
use std::cell::{Cell, RefCell};
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::ptr::null_mut;

const FLAG: &str = "--statusline";
const MAX_INPUT: u64 = 2 * 1024 * 1024;
const DIRECTORY: &str = "notch/claude-usage";
const PRIVATE: u32 = 0o700;
const FULL: f64 = 100.;
const BAR: &str = "notch/claude-gauge-bar";
const REMAINING: &str = "notch/claude-remaining";
const NOTICE: &str = "notch/claude-reset-notice";
const ON: &str = "on";
const OFF: &str = "off";
const MILLIS: f64 = 1000.;
pub(crate) const TITLE: &str = "Claude usage";

#[link(name = "gio-2.0")]
extern "C" {
    fn g_file_monitor_file(f: Obj, flags: Int, cancel: Obj, error: *mut Obj) -> Obj;
    fn g_file_monitor_cancel(m: Obj) -> Int;
}
thread_local! {
    static DATA: RefCell<store::Usage> = RefCell::default();
    static MONITOR: Cell<Obj> = const{Cell::new(null_mut())};
    static TIMER: Cell<UInt> = const{Cell::new(0)};
    static SETTINGS: Cell<[bool;3]> = const{Cell::new([false,false,true])};
    static NEXT: Cell<f64> = const{Cell::new(f64::INFINITY)};
}
fn time() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}
fn directory() -> Option<PathBuf> {
    crate::shelf::state_file(DIRECTORY).ok()
}
pub(super) fn cli() -> bool {
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new(FLAG)) {
        return false;
    }
    let mut bytes = Vec::new();
    if std::io::stdin()
        .take(MAX_INPUT + 1)
        .read_to_end(&mut bytes)
        .is_ok()
        && bytes.len() as u64 <= MAX_INPUT
    {
        if let Ok(payload) = serde_json::from_slice(&bytes) {
            println!("{}", store::line(&payload));
            if let (Some(home), Some(dir)) = (std::env::var_os("HOME"), directory()) {
                let _ = store::ingest(&PathBuf::from(home), &dir, &payload, time());
            }
        }
    }
    true
}
pub(crate) fn value() -> Option<f64> {
    DATA.with(|d| {
        d.borrow()
            .limits
            .iter()
            .flatten()
            .map(|l| l.current(time()))
            .max_by(f64::total_cmp)
    })
}
pub(super) fn options() -> [bool; 3] {
    SETTINGS.get()
}
fn read_options() -> [bool; 3] {
    [BAR, REMAINING, NOTICE].map(|key| {
        crate::shelf::state_file(key)
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map_or(key == NOTICE, |s| s.trim() == ON)
    })
}
unsafe fn refresh() {
    if let Some(dir) = directory() {
        DATA.replace(store::read(&dir));
    }
    schedule();
    crate::media::wings::refresh_usage();
    panel::refresh();
}
unsafe fn schedule() {
    let old = TIMER.replace(0);
    if old != 0 {
        g_source_remove(old);
    }
    let now = time();
    let next = DATA.with(|d| {
        d.borrow()
            .limits
            .iter()
            .flatten()
            .filter(|l| l.used > 0. && l.reset > now)
            .map(|l| l.reset)
            .min_by(f64::total_cmp)
    });
    NEXT.set(next.unwrap_or(f64::INFINITY));
    if let Some(at) = next {
        TIMER.set(g_timeout_add(
            ((at - now) * MILLIS).ceil().clamp(1., u32::MAX as f64) as UInt,
            deadline,
            null_mut(),
        ));
    }
}
unsafe extern "C" fn deadline(_: Obj) -> Int {
    TIMER.set(0);
    if time() >= NEXT.get() && options()[2] {
        if let Some(u) = crate::ui() {
            u.push.usage();
        }
    }
    schedule();
    panel::refresh();
    crate::media::wings::refresh_usage();
    FALSE
}
unsafe extern "C" fn changed(_: Obj, _: Obj, _: Obj, _: Int, _: Obj) {
    refresh();
}
pub(super) unsafe fn start() {
    let Some(dir) = directory() else { return };
    if std::fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE)
        .create(&dir)
        .is_err()
    {
        return;
    }
    let path = dir.join(store::SNAPSHOT);
    let Ok(bytes) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return;
    };
    let file = g_file_new_for_path(bytes.as_ptr());
    let mon = g_file_monitor_file(file, 0, null_mut(), null_mut());
    g_object_unref(file);
    if !mon.is_null() {
        MONITOR.set(mon);
        signal!(mon, "changed", changed);
    }
    SETTINGS.set(read_options());
    refresh();
}
pub(super) unsafe fn stop() {
    let mon = MONITOR.replace(null_mut());
    if !mon.is_null() {
        g_file_monitor_cancel(mon);
        g_object_unref(mon);
    }
    let timer = TIMER.replace(0);
    if timer != 0 {
        g_source_remove(timer);
    }
}
pub(crate) use panel::{gauge, show};
fn tr<'a>(en: &'a str, vi: &'a str) -> &'a str {
    if crate::language::vietnamese() {
        vi
    } else {
        en
    }
}
pub(super) fn reset_card() -> crate::push::Card {
    crate::push::Card {
        id: Some("claude-limit-reset".into()),
        title: tr("Claude limit reset", "Hạn mức Claude đã đặt lại").into(),
        body: tr(
            "Claude Code usage is available again",
            "Có thể tiếp tục dùng Claude Code",
        )
        .into(),
        icon: Some("view-refresh-symbolic".into()),
        tone: "green".into(),
        progress: None,
        open: None,
        urgent: false,
        duration: std::time::Duration::from_secs(5),
    }
}
