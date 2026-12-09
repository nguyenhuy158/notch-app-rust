use super::*;
use cocoa::base::BOOL;
use std::cell::{Cell, RefCell};
mod device;
mod level;
use level::Kind;
pub(crate) use level::Level;

const PREF: &str = "alerts.hud";
const SYSTEM: u32 = 14;
const AUXILIARY: i16 = 8;
const DOWN: usize = 0xa00;
const STATE_MASK: usize = 0xff00;
const KEY_SHIFT: u32 = 16;
const OPTION: usize = 1 << 19;
const SHIFT: usize = 1 << 17;
const HID: u32 = 0;
const SESSION: u32 = 1;
const TAP_TIMEOUT: u32 = u32::MAX - 1;
const DURATION: f64 = 1.6;
const ACCESS_CHANGED: &str = "com.apple.accessibility.api";
const BETTER_OSD: &str = "com.betterdisplay.BetterDisplay.osd";
const BETTER_REQUEST: &str = "com.betterdisplay.BetterDisplay.request";
const BETTER_ID: &str = "pro.betterdisplay.BetterDisplay";
const BETTER_ENABLE: &str =
    r#"{"commands":["set"],"parameters":{"osdIntegrationNotification":"on"}}"#;
const LAUNCHED: &str = "NSWorkspaceDidLaunchApplicationNotification";
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
}
thread_local! {
    static TARGET:Cell<id>=const{Cell::new(nil)};
    static TAP:RefCell<Option<keyboard::Tap>>=const{RefCell::new(None)};
}
unsafe fn ns(s: &str) -> id {
    let v = NSString::alloc(nil).init_str(s);
    msg_send![v, autorelease]
}
unsafe fn enabled() -> bool {
    let d: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let v: id = msg_send![d,objectForKey:ns(PREF)];
    v == nil || {
        let yes: BOOL = msg_send![v, boolValue];
        yes == YES
    }
}
unsafe fn available() -> Option<id> {
    let screen = display::target();
    (screen != nil
        && tabs::is_collapsed()
        && !focus::alert_visible()
        && !display::minimal::covered(screen))
    .then_some(screen)
}
fn keydown(subtype: i16, data: usize, flags: usize) -> Option<(u16, bool)> {
    if subtype != AUXILIARY
        || data & STATE_MASK != DOWN
        || flags & OPTION != 0 && flags & SHIFT == 0
    {
        return None;
    }
    let key = (data >> KEY_SHIFT) as u16;
    level::kind(key)?;
    Some((key, flags & OPTION != 0))
}
fn dispatch<S>(
    sub: i16,
    data: usize,
    flags: usize,
    screen: impl FnOnce() -> Option<S>,
    change: impl FnOnce(Kind, S, u16, bool) -> Option<Level>,
    show: impl FnOnce(Level),
) -> bool {
    let Some((key, fine)) = keydown(sub, data, flags) else {
        return false;
    };
    let Some(target) = screen() else {
        return false;
    };
    let Some(kind) = level::kind(key) else {
        return false;
    };
    let Some(level) = change(kind, target, key, fine) else {
        return false;
    };
    show(level);
    true
}
extern "C" fn event(_: id, kind: u32, event: id, _: id) -> id {
    unsafe {
        if kind >= TAP_TIMEOUT {
            TAP.with_borrow(|t| {
                if let Some(t) = t {
                    t.resume()
                }
            });
            return event;
        }
        if kind != SYSTEM {
            return event;
        }
        let e: id = msg_send![class!(NSEvent),eventWithCGEvent:event];
        if e == nil {
            return event;
        }
        let sub: i16 = msg_send![e, subtype];
        if sub != AUXILIARY {
            return event;
        }
        let data: isize = msg_send![e, data1];
        let flags: usize = msg_send![e, modifierFlags];
        let handled = dispatch(
            sub,
            data as usize,
            flags,
            || available(),
            |k, screen, key, fine| device::change(k, screen, key, fine),
            |level| input_source::show(input_source::Peek::Hud(level), DURATION),
        );
        if handled {
            return nil;
        }
        event
    }
}
unsafe fn request() {
    if !enabled() {
        return;
    }
    let apps: id = msg_send![class!(NSRunningApplication),runningApplicationsWithBundleIdentifier:ns(BETTER_ID)];
    let count: usize = msg_send![apps, count];
    if count != 0 {
        let center: id = msg_send![class!(NSDistributedNotificationCenter), defaultCenter];
        let _: () = msg_send![center,postNotificationName:ns(BETTER_REQUEST) object:ns(BETTER_ENABLE) userInfo:nil deliverImmediately:YES];
    }
}
extern "C" fn sync(_: &Object, _: Sel, _: id) {
    unsafe {
        TAP.with_borrow_mut(|t| {
            *t = None;
            if enabled() && AXIsProcessTrusted() {
                *t = keyboard::Tap::filtered(HID, 1 << SYSTEM, event)
                    .or_else(|| keyboard::Tap::filtered(SESSION, 1 << SYSTEM, event));
                if let Some(t) = t {
                    t.start();
                }
            }
        });
        request();
    }
}
extern "C" fn trust_changed(this: &Object, _: Sel, _: id) {
    const TRUST_SETTLE: f64 = 0.5;
    unsafe {
        let _: () =
            msg_send![this,performSelector:sel!(sync:) withObject:nil afterDelay:TRUST_SETTLE];
    }
}
extern "C" fn launch(this: &Object, _: Sel, n: id) {
    unsafe {
        let info: id = msg_send![n, userInfo];
        let app: id = msg_send![info,objectForKey:ns("NSWorkspaceApplicationKey")];
        let bid: id = msg_send![app, bundleIdentifier];
        let matches: BOOL = msg_send![bid,isEqualToString:ns(BETTER_ID)];
        if matches == YES {
            let _: () = msg_send![this,performSelector:sel!(sync:) withObject:nil afterDelay:1f64];
        }
    }
}
fn better_level(json: &str, display: u32) -> Option<Level> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    if v["displayID"].as_u64()? != u64::from(display) || v["systemIconID"].as_i64()? != 1 {
        return None;
    }
    let max = v["maxValue"].as_f64()?;
    let value = v["value"].as_f64()?;
    (max > 0. && value.is_finite() && max.is_finite()).then(|| Level {
        kind: Kind::Display,
        gain: value.clamp(0., max) / max,
        muted: false,
    })
}
extern "C" fn osd(_: &Object, _: Sel, n: id) {
    unsafe {
        if !enabled() {
            return;
        }
        let Some(screen) = available() else { return };
        if !device::built_in(screen) {
            return;
        }
        let s: id = msg_send![n, object];
        let valid: BOOL = msg_send![s,isKindOfClass:class!(NSString)];
        if valid != YES {
            return;
        }
        let p: *const libc::c_char = msg_send![s, UTF8String];
        if !p.is_null() {
            if let Ok(json) = std::ffi::CStr::from_ptr(p).to_str() {
                if let Some(level) = better_level(json, display::minimal::number(screen)) {
                    input_source::show(input_source::Peek::Hud(level), DURATION);
                }
            }
        }
    }
}
extern "C" fn toggle(this: &Object, s: Sel, b: id) {
    unsafe {
        let d: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
        let state: isize = msg_send![b, state];
        let _: () = msg_send![d,setBool:if state==0{NO}else{YES} forKey:ns(PREF)];
        sync(this, s, nil);
    }
}
pub(crate) unsafe fn start() {
    let mut c = ClassDecl::new("NotchSystemHUD", class!(NSObject)).unwrap();
    for (s, f) in [
        (sel!(sync:), sync as extern "C" fn(&Object, Sel, id)),
        (sel!(osd:), osd),
        (sel!(launch:), launch),
        (sel!(trustChanged:), trust_changed),
        (sel!(toggle:), toggle),
    ] {
        c.add_method(s, f);
    }
    let target: id = msg_send![c.register(), new];
    TARGET.set(target);
    let center: id = msg_send![class!(NSDistributedNotificationCenter), defaultCenter];
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let local: id = msg_send![ws, notificationCenter];
    for (center, name, action) in [
        (center, ACCESS_CHANGED, sel!(trustChanged:)),
        (center, BETTER_OSD, sel!(osd:)),
        (local, LAUNCHED, sel!(launch:)),
    ] {
        let _: () = msg_send![center,addObserver:target selector:action name:ns(name) object:nil];
    }
    sync(&*target, sel!(sync:), nil);
}
pub(crate) unsafe fn preference(root: id, frame: NSRect) {
    let title = language::localized(
        "Âm lượng và độ sáng trên notch",
        "Volume and brightness on the notch",
    );
    let b: id = msg_send![class!(NSButton),checkboxWithTitle:title target:TARGET.get() action:sel!(toggle:)];
    let _: () = msg_send![b,setState:enabled() as isize];
    let _: () = msg_send![b,setFrame:frame];
    let _: () = msg_send![root,addSubview:b];
}
#[test]
fn releases_option_settings_and_external_displays_pass_through() {
    assert_eq!(keydown(8, 0xa00, 0), Some((0, false)));
    assert_eq!(keydown(8, 0xb00, 0), None);
    assert_eq!(keydown(8, 0xa00, OPTION), None);
    assert_eq!(keydown(8, 0xa00, OPTION | SHIFT), Some((0, true)));
    let json = r#"{"systemIconID":1,"displayID":9,"value":50,"maxValue":100}"#;
    assert_eq!(better_level(json, 9).unwrap().gain, 0.5);
    assert_eq!(better_level(json, 8), None);
}

#[test]
fn default_hud_retains_unhandled_events_and_no_write_occurs_when_hidden() {
    let never =
        |_: Kind, _: (), _: u16, _: bool| -> Option<Level> { panic!("unexpected hardware access") };
    assert!(!dispatch(
        AUXILIARY,
        DOWN,
        0,
        || None::<()>,
        never,
        |_| panic!("unexpected peek")
    ));
    assert!(!dispatch(
        AUXILIARY,
        0xb00,
        0,
        || Some(()),
        never,
        |_| panic!("unexpected peek")
    ));
    assert!(!dispatch(
        AUXILIARY,
        DOWN,
        0,
        || Some(()),
        |_, _, _, _| None,
        |_| panic!("unexpected peek")
    ));
    let mut peek = None;
    assert!(dispatch(
        AUXILIARY,
        DOWN,
        OPTION | SHIFT,
        || Some(()),
        |kind, _, key, fine| Some(
            Level {
                kind,
                gain: 0.5,
                muted: false
            }
            .adjust(key, fine)
        ),
        |v| peek = Some(v)
    ));
    assert_eq!(peek.unwrap().gain, 0.515625);
}
