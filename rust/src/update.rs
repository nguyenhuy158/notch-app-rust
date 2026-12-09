use super::*;
use crate::language::localized;
use cocoa::base::BOOL;
use std::cell::Cell;
use std::ffi::CStr;
use std::time::{SystemTime, UNIX_EPOCH};
mod feed;
use feed::Version;
const AUTO: &str = "update.daily";
const CHECKED: &str = "update.checked";
const ATTEMPT: &str = "update.attempt";
const FOUND: &str = "update.release";
const DAY: f64 = 86400.;
const CACHE: f64 = 900.;
const TAG_CHECK: isize = 1;
const TAG_DAILY: isize = 2;
const TAG_DATE: isize = 3;
const FIRST: isize = 1000;
thread_local! {static BUSY:Cell<bool>=const{Cell::new(false)};static MANUAL:Cell<bool>=const{Cell::new(false)};static TIMER:Cell<id>=const{Cell::new(nil)};}
static RESULT: std::sync::Mutex<Option<Version>> = std::sync::Mutex::new(None);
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
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn string(v: id) -> Option<String> {
    if v == nil {
        return None;
    }
    let c: *const i8 = msg_send![v, UTF8String];
    (!c.is_null()).then(|| CStr::from_ptr(c).to_string_lossy().into_owned())
}
unsafe fn daily() -> bool {
    let on: BOOL = msg_send![defaults(),boolForKey:ns(AUTO)];
    on == YES
}
unsafe fn time(key: &str) -> f64 {
    msg_send![defaults(),doubleForKey:ns(key)]
}
unsafe fn cached() -> Option<Version> {
    let v: id = msg_send![defaults(),stringForKey:ns(FOUND)];
    Version::parse(&string(v)?)
}
fn installed() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("release version")
}
unsafe fn history() -> id {
    let last = time(CHECKED);
    if last <= 0. {
        return localized("Chưa kiểm tra lần nào", "Not checked yet");
    }
    let d: id = msg_send![class!(NSDate),dateWithTimeIntervalSince1970:last];
    const SHORT: usize = 1;
    let date: id = msg_send![class!(NSDateFormatter),localizedStringFromDate:d dateStyle:SHORT timeStyle:SHORT];
    let prefix = localized("Lần kiểm tra gần nhất: ", "Last checked: ");
    msg_send![prefix,stringByAppendingString:date]
}
unsafe fn open(v: Version) {
    let u: id = msg_send![class!(NSURL),URLWithString:ns(&v.page())];
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let _: BOOL = msg_send![ws,openURL:u];
}
unsafe fn report(found: Option<Version>) {
    let current = installed();
    let update = found.filter(|v| *v > current);
    let (heading, body) = match found {
        Some(v) if v > current => (
            localized("Có bản cập nhật", "Update available"),
            localized(
                &format!("Notch {v} đã phát hành. Bản đang dùng là {current}."),
                &format!("Notch {v} is available. You have {current}."),
            ),
        ),
        Some(_) => (
            localized("Notch đã được cập nhật", "Notch is up to date"),
            localized(
                &format!("Đang sử dụng Notch {current}."),
                &format!("You are using Notch {current}."),
            ),
        ),
        None => (
            localized("Không thể kiểm tra cập nhật", "Could not check for updates"),
            localized(
                "Kiểm tra kết nối mạng rồi thử lại.",
                "Check your connection and try again.",
            ),
        ),
    };
    let a: id = msg_send![class!(NSAlert), new];
    let _: () = msg_send![a,setMessageText:heading];
    let _: () = msg_send![a,setInformativeText:body];
    if update.is_some() {
        let _: id = msg_send![a,addButtonWithTitle:localized("Xem bản phát hành","View release")];
    }
    let _: id = msg_send![a,addButtonWithTitle:localized("Đóng","Close")];
    let r: isize = msg_send![a, runModal];
    let _: () = msg_send![a, release];
    if let Some(v) = update.filter(|_| r == FIRST) {
        open(v)
    }
}
extern "C" fn view_release(_: &Class, _: Sel, _: id) {
    unsafe {
        if let Some(v) = cached() {
            open(v)
        }
    }
}
extern "C" fn finished(_: &Class, _: Sel, _: id) {
    unsafe {
        BUSY.set(false);
        let found = RESULT.lock().unwrap().take();
        if let Some(v) = found {
            let _: () = msg_send![defaults(),setDouble:now() forKey:ns(CHECKED)];
            let _: () = msg_send![defaults(),setObject:ns(&v.to_string()) forKey:ns(FOUND)];
        }
        let manual = MANUAL.replace(false);
        if manual {
            report(found)
        } else if daily() {
            if let Some(v) = found.filter(|v| *v > installed()) {
                focus::show_alert(
                    localized("Có bản cập nhật Notch", "Notch update available"),
                    ns(&v.to_string()),
                    "arrow.down.circle",
                    target() as *const Class as id,
                    sel!(openUpdateRelease:),
                    6.,
                );
            }
        }
        schedule();
    }
}
unsafe fn check(manual: bool) {
    if manual {
        MANUAL.set(true)
    }
    if BUSY.get() {
        return;
    }
    let age = now() - time(CHECKED);
    if manual && (0.0..CACHE).contains(&age) {
        if let Some(v) = cached() {
            MANUAL.set(false);
            report(Some(v));
            return;
        }
    }
    BUSY.set(true);
    let _: () = msg_send![defaults(),setDouble:now() forKey:ns(ATTEMPT)];
    std::thread::spawn(|| {
        let v = feed::latest();
        *RESULT.lock().unwrap() = v;
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let _: () = msg_send![target(),performSelectorOnMainThread:sel!(updateFinished:) withObject:nil waitUntilDone:NO];
            let _: () = msg_send![pool, drain];
        }
    });
}
extern "C" fn check_now(_: &Class, _: Sel, _: id) {
    unsafe { check(true) }
}
extern "C" fn tick(_: &Class, _: Sel, _: id) {
    unsafe {
        if daily() {
            check(false)
        }
    }
}
unsafe fn schedule() {
    let old = TIMER.replace(nil);
    if old != nil {
        let _: () = msg_send![old, invalidate];
        let _: () = msg_send![old, release];
    }
    if daily() {
        let delay = (time(ATTEMPT) + DAY - now()).clamp(1., DAY);
        let timer: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:delay target:target() selector:sel!(dailyUpdate:) userInfo:nil repeats:NO];
        TIMER.set(msg_send![timer, retain]);
    }
}
extern "C" fn toggle(_: &Class, _: Sel, _: id) {
    unsafe {
        let _: () = msg_send![defaults(),setBool:if daily(){NO}else{YES} forKey:ns(AUTO)];
        schedule();
    }
}
extern "C" fn menu_refresh(_: &Class, _: Sel, menu: id) {
    unsafe {
        let check: id = msg_send![menu,itemWithTag:TAG_CHECK];
        let _: () = msg_send![check,setEnabled:if BUSY.get(){NO}else{YES}];
        let _: () = msg_send![check,setTitle:if BUSY.get(){localized("Đang kiểm tra…","Checking…")}else{localized("Kiểm tra ngay…","Check now…")}];
        let toggle: id = msg_send![menu,itemWithTag:TAG_DAILY];
        let _: () = msg_send![toggle,setState:isize::from(daily())];
        let date: id = msg_send![menu,itemWithTag:TAG_DATE];
        let _: () = msg_send![date,setTitle:history()];
    }
}
unsafe fn target() -> &'static Class {
    Class::get("NotchUpdateActions").unwrap_or_else(|| {
        let mut d = ClassDecl::new("NotchUpdateActions", class!(NSObject)).unwrap();
        for (s, f) in [
            (
                sel!(checkUpdate:),
                check_now as extern "C" fn(&Class, Sel, id),
            ),
            (sel!(toggleDailyUpdate:), toggle),
            (sel!(menuNeedsUpdate:), menu_refresh),
            (sel!(dailyUpdate:), tick),
            (sel!(updateFinished:), finished),
            (sel!(openUpdateRelease:), view_release),
        ] {
            d.add_class_method(s, f)
        }
        d.register()
    })
}
pub(crate) unsafe fn start() {
    schedule()
}
pub(crate) unsafe fn add_menu(menu: id) {
    let title = localized("Cập nhật Notch", "Notch updates");
    let menuitem: id = msg_send![menu,addItemWithTitle:title action:nil keyEquivalent:ns("")];
    let sub: id = msg_send![class!(NSMenu), new];
    let _: () = msg_send![sub,setAutoenablesItems:NO];
    for (title, action, tag) in [
        (
            localized("Kiểm tra ngay…", "Check now…"),
            Some(sel!(checkUpdate:)),
            TAG_CHECK,
        ),
        (
            localized("Tự động kiểm tra hằng ngày", "Check automatically each day"),
            Some(sel!(toggleDailyUpdate:)),
            TAG_DAILY,
        ),
        (history(), None, TAG_DATE),
    ] {
        let item: id = if let Some(action) = action {
            msg_send![sub,addItemWithTitle:title action:action keyEquivalent:ns("")]
        } else {
            msg_send![sub,addItemWithTitle:title action:nil keyEquivalent:ns("")]
        };
        let _: () = msg_send![item,setTag:tag];
        let _: () = msg_send![item,setTarget:target()];
        let _: () = msg_send![item,setEnabled:if action.is_some(){YES}else{NO}];
    }
    let _: () = msg_send![sub,setDelegate:target()];
    let _: () = msg_send![menuitem,setSubmenu:sub];
    let _: () = msg_send![sub, release];
}
