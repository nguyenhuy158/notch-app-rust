use super::*;
use block::{Block, ConcreteBlock};
use cocoa::base::BOOL;
use std::{
    cell::Cell,
    ffi::c_void,
    time::{Duration, Instant},
};

const PREF: &str = "alerts.network";
const SATISFIED: i32 = 1;
const WIFI: i32 = 1;
const WIRED: i32 = 3;
const DEBOUNCE: Duration = Duration::from_secs(4);
const WAKE: Duration = Duration::from_secs(20);
const LOST_SECONDS: f64 = 8.;
const BACK_SECONDS: f64 = 2.5;
pub(super) const LOST: &str = "antenna.radiowaves.left.and.right.slash";
const BACK: &str = "antenna.radiowaves.left.and.right";
const SETTINGS: &str = "x-apple.systempreferences:com.apple.Network-Settings.extension";
type Network = *mut c_void;
#[link(name = "Network", kind = "framework")]
extern "C" {
    fn nw_path_monitor_create() -> Network;
    fn nw_path_monitor_set_queue(m: Network, q: *const c_void);
    fn nw_path_monitor_set_update_handler(m: Network, b: *const c_void);
    fn nw_path_monitor_start(m: Network);
    fn nw_path_get_status(p: Network) -> i32;
    fn nw_path_uses_interface_type(p: Network, i: i32) -> bool;
}
extern "C" {
    static _dispatch_main_q: u8;
}
#[derive(Clone, Copy)]
enum Link {
    Wifi,
    Ethernet,
    Other,
}
thread_local! {
static TARGET:Cell<id>=const{Cell::new(nil)};
static ONLINE:Cell<Option<bool>>=const{Cell::new(None)};
static ENABLED:Cell<bool>=const{Cell::new(true)};
static SHOWN:Cell<bool>=const{Cell::new(false)};
static TIMER:Cell<id>=const{Cell::new(nil)};
static GRACE:Cell<Option<Instant>>=const{Cell::new(None)};
}
unsafe fn ns(value: &str) -> id {
    let s = NSString::alloc(nil).init_str(value);
    msg_send![s, autorelease]
}
unsafe fn cancel() {
    let old = TIMER.replace(nil);
    if old != nil {
        let _: () = msg_send![old, invalidate];
    }
}
fn delay(now: Instant, wake: Option<Instant>) -> Duration {
    DEBOUNCE.max(wake.map_or(Duration::ZERO, |end| end.saturating_duration_since(now)))
}
unsafe fn arm() {
    cancel();
    let duration = delay(Instant::now(), GRACE.get()).as_secs_f64();
    TIMER.set(msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:duration target:TARGET.get() selector:sel!(confirmLoss:) userInfo:nil repeats:NO]);
}
unsafe fn update(online: bool, link: Link) {
    let Some(old) = ONLINE.replace(Some(online)) else {
        return;
    };
    if old == online {
        return;
    }
    if online {
        crate::chirp::sync(true);
        cancel();
        if !SHOWN.replace(false) {
            return;
        }
        focus::clear_alert_for(TARGET.get());
        if ENABLED.get() {
            let l = language::localized;
            let detail = match link {
                Link::Wifi => l("Đang dùng Wi-Fi.", "Using Wi-Fi."),
                Link::Ethernet => l("Đang dùng mạng dây.", "Using Ethernet."),
                Link::Other => l(
                    "Kết nối Internet đã ổn.",
                    "Your Internet connection is back.",
                ),
            };
            focus::show_alert(
                l("Đã có mạng lại", "Back online"),
                detail,
                BACK,
                nil,
                sel!(openNetwork:),
                BACK_SECONDS,
            );
        }
    } else if ENABLED.get() {
        arm()
    }
}
extern "C" fn confirm(_: &Object, _: Sel, _: id) {
    unsafe {
        TIMER.set(nil);
        if ONLINE.get() != Some(false) || !ENABLED.get() {
            return;
        }
        SHOWN.set(true);
        let l = language::localized;
        focus::show_alert(
            l("Mất kết nối Internet", "No Internet connection"),
            l(
                "Kết nối Wi-Fi, Ethernet hoặc điểm truy cập.",
                "Connect to Wi-Fi, Ethernet, or a hotspot.",
            ),
            LOST,
            TARGET.get(),
            sel!(openNetwork:),
            LOST_SECONDS,
        );
    }
}
extern "C" fn wake(_: &Object, _: Sel, _: id) {
    unsafe {
        GRACE.set(Some(Instant::now() + WAKE));
        if TIMER.get() != nil {
            arm();
        }
    }
}
extern "C" fn open(_: &Object, _: Sel, _: id) {
    unsafe {
        let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let url: id = msg_send![class!(NSURL),URLWithString:ns(SETTINGS)];
        let _: BOOL = msg_send![ws,openURL:url];
    }
}
extern "C" fn toggle(_: &Object, _: Sel, sender: id) {
    unsafe {
        let state: isize = msg_send![sender, state];
        let on = state != 0;
        let d: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
        let _: () = msg_send![d,setBool:on forKey:ns(PREF)];
        ENABLED.set(on);
        if !on {
            cancel();
            SHOWN.set(false);
            focus::clear_alert_for(TARGET.get());
        }
    }
}
pub(crate) unsafe fn start() {
    if TARGET.get() != nil {
        return;
    }
    let mut c = ClassDecl::new("NotchNetworkAlerts", class!(NSObject)).unwrap();
    for (s, f) in [
        (sel!(networkWake:), wake as extern "C" fn(&Object, Sel, id)),
        (sel!(confirmLoss:), confirm),
        (sel!(openNetwork:), open),
        (sel!(toggleNetwork:), toggle),
    ] {
        c.add_method(s, f);
    }
    let target: id = msg_send![c.register(), new];
    TARGET.set(target);
    let d: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let value: id = msg_send![d,objectForKey:ns(PREF)];
    ENABLED.set(
        value == nil || {
            let v: BOOL = msg_send![value, boolValue];
            v == YES
        },
    );
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let center: id = msg_send![ws, notificationCenter];
    let _: () = msg_send![center,addObserver:target selector:sel!(networkWake:) name:ns("NSWorkspaceDidWakeNotification") object:nil];
    let monitor = nw_path_monitor_create();
    if monitor.is_null() {
        return;
    }
    nw_path_monitor_set_queue(monitor, (&raw const _dispatch_main_q).cast());
    let cb = ConcreteBlock::new(|p: Network| {
        let link = if nw_path_uses_interface_type(p, WIFI) {
            Link::Wifi
        } else if nw_path_uses_interface_type(p, WIRED) {
            Link::Ethernet
        } else {
            Link::Other
        };
        update(nw_path_get_status(p) == SATISFIED, link);
    })
    .copy();
    nw_path_monitor_set_update_handler(monitor, (&*cb as *const Block<(Network,), ()>).cast());
    nw_path_monitor_start(monitor);
}
pub(crate) unsafe fn preference(root: id, frame: NSRect) {
    let b: id = msg_send![class!(NSButton),checkboxWithTitle:language::localized("Báo mất và có mạng lại","Network connection alerts") target:TARGET.get() action:sel!(toggleNetwork:)];
    let _: () = msg_send![b,setFrame:frame];
    let _: () = msg_send![b,setState:ENABLED.get() as isize];
    let _: () = msg_send![root,addSubview:b];
}
#[test]
fn normal_disconnect_debounces_and_wake_extends_grace() {
    let now = Instant::now();
    assert_eq!(delay(now, None), DEBOUNCE);
    assert_eq!(delay(now, Some(now + WAKE)), WAKE);
    assert_eq!(delay(now + WAKE, Some(now)), DEBOUNCE);
}
