mod codex;
pub(crate) mod embedded;
mod stats;
mod panel;
pub(crate) mod popover;
#[path = "../../shared/claude_usage.rs"]
mod store;
use super::*;
use std::cell::{Cell, RefCell};

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use store::Usage;

const FLAG: &str = "--statusline";
const NOTIFICATION: &str = "dev.nguyenhuy158.roost-rust.claude-usage-changed";
const MAX_INPUT: u64 = 2 * 1024 * 1024;
const STYLE: &str = "claude.usageStyle";
const SHOW: &str = "claude.usageShow";
const REMAINING: &str = "remaining";
const BAR: &str = "bar";
const NOTICE: &str = "claude.resetNotice";

thread_local! {static STATE:RefCell<Usage>=RefCell::new(Usage::default());static TIMER:Cell<id>=const{Cell::new(nil)};static VIEWED:Cell<[bool;2]>=const{Cell::new([false;2])};}
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}
fn folder(home: &Path) -> PathBuf {
    home.join("Library/Application Support/Roost Rust/Claude Usage")
}
fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}
unsafe fn ns(s: &str) -> id {
    let v = NSString::alloc(nil).init_str(s);
    msg_send![v, autorelease]
}
unsafe fn notice_name() -> id {
    ns(NOTIFICATION)
}
pub(crate) fn cli() -> bool {
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new(FLAG)) {
        return false;
    }
    let mut b = Vec::new();
    if std::io::stdin()
        .take(MAX_INPUT + 1)
        .read_to_end(&mut b)
        .is_err()
        || b.len() as u64 > MAX_INPUT
    {
        return true;
    }
    if let Ok(obj) = serde_json::from_slice(&b) {
        println!("{}", store::line(&obj));
        if let Some(home) = home() {
            if let Ok(true) = store::ingest(&home, &folder(&home), &obj, now()) {
                unsafe {
                    let pool = NSAutoreleasePool::new(nil);
                    let center: id =
                        msg_send![class!(NSDistributedNotificationCenter), defaultCenter];
                    let _: () = msg_send![center,postNotificationName:notice_name() object:nil userInfo:nil deliverImmediately:YES];
                    let _: () = msg_send![pool, drain];
                }
            }
        }
    }
    true
}
pub(crate) fn has_data() -> bool {
    STATE.with_borrow(|s| s.limits.iter().any(Option::is_some))
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn option(key: &str, value: &str) -> bool {
    let v: id = msg_send![defaults(),stringForKey:ns(key)];
    if v == nil {
        return false;
    }
    let yes: cocoa::base::BOOL = msg_send![v,isEqualToString:ns(value)];
    yes == YES
}
pub(crate) fn gauge(tighter: bool) -> Option<(f64, bool, f64)> {
    STATE.with_borrow(|s| {
        let at = now();
        let mut values = s.limits.into_iter().flatten().map(|l| l.current(at));
        let used = if tighter {
            values.max_by(f64::total_cmp)
        } else {
            values.next()
        }?;
        unsafe {
            Some((
                if option(SHOW, REMAINING) {
                    100. - used
                } else {
                    used
                },
                option(STYLE, BAR),
                used,
            ))
        }
    })
}
fn command(exe: &Path) -> String {
    let escaped = exe.to_string_lossy().replace('\'', "'\\''");
    format!("'{escaped}' {FLAG}")
}
unsafe fn refresh_ui() {
    panel::draw();
    embedded::draw();
    crate::wings::choices::refresh();
    crate::actions::usage_changed();
}
unsafe fn load() {
    if let Some(home) = home() {
        STATE.replace(store::read(&folder(&home)));
    }
    schedule(false);
    refresh_ui();
}
extern "C" fn receive(_: &Object, _: Sel, _: id) {
    unsafe {
        load();
    }
}
extern "C" fn deadline(_: &Object, _: Sel, _: id) {
    unsafe {
        schedule(true);
        refresh_ui();
    }
}
unsafe fn schedule(alert: bool) {
    let prior = TIMER.replace(nil);
    if prior != nil {
        let _: () = msg_send![prior, invalidate];
    }
    let at = now();
    let limits = STATE.with_borrow(|s| s.limits);
    let future = limits.map(|l| l.is_some_and(|l| l.used > 0. && l.reset > at));
    let was = VIEWED.replace(future);
    if alert {
        let def = defaults();
        let val: id = msg_send![def,objectForKey:ns(NOTICE)];
        let notices = val == nil || {
            let v: cocoa::base::BOOL = msg_send![val, boolValue];
            v == YES
        };
        if notices && was.into_iter().zip(future).any(|(a, b)| a && !b) {
            focus::show_alert(
                language::localized("Hạn mức Claude đã đặt lại", "Claude limit reset"),
                language::localized(
                    "Có thể tiếp tục dùng Claude Code",
                    "Claude Code usage is available again",
                ),
                "arrow.counterclockwise.circle.fill",
                panel::target(),
                sel!(showUsage:),
                5.,
            );
        }
    }
    let soon = limits
        .into_iter()
        .flatten()
        .filter(|l| l.used > 0. && l.reset > at)
        .map(|l| l.reset - at)
        .min_by(f64::total_cmp);
    if let Some(delay) = soon {
        let t: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:delay target:panel::target() selector:sel!(usageDeadline:) userInfo:nil repeats:NO];
        TIMER.set(t);
    }
}
pub(crate) unsafe fn start() {
    let h = panel::target();
    let c: id = msg_send![class!(NSDistributedNotificationCenter), defaultCenter];
    let _: () =
        msg_send![c,addObserver:h selector:sel!(usageChanged:) name:notice_name() object:nil];
    load();
}
pub(crate) use panel::{gauge_icon, show};
