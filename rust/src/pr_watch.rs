use super::*;
#[path = "../../shared/pr_base_watch.rs"]
mod core;
mod panel;
use crate::language::localized as l;
use cocoa::base::BOOL;
use core::{Pr, Report};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, VecDeque},
    ffi::{c_void, CStr},
    path::PathBuf,
};
const ENABLED: &str = "prBase.enabled";
const ORG: &str = "prBase.org";
const BASE: &str = "prBase.base";
const WARNED: &str = "prBase.warned";
const MAIN: &str = "main";
const INTERVAL: f64 = 300.;
const TOLERANCE: f64 = 120.;
const START: f64 = 15.;
const WAKE: f64 = 20.;
const NOTICE: f64 = 20.;
const DEBOUNCE: f64 = 1.2;
const GH_PATHS: [&str; 3] = ["/opt/homebrew/bin/gh", "/usr/local/bin/gh", "/usr/bin/gh"];
const SYMBOL: &str = "arrow.triangle.branch";
thread_local! {
 static TARGET:Cell<id>=const{Cell::new(nil)};
 static TIMER:Cell<id>=const{Cell::new(nil)};
 static STATE:RefCell<State>=RefCell::new(State::default());
}
#[derive(Default)]
struct State {
    report: Report,
    problem: Option<String>,
    checked: bool,
    checking: bool,
    generation: usize,
    moving: BTreeSet<String>,
    notices: VecDeque<Pr>,
    current: Option<Pr>,
}
extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        callback: extern "C" fn(*mut c_void),
    );
}
fn deliver(f: impl FnOnce() + 'static + Send) {
    extern "C" fn call(ptr: *mut c_void) {
        unsafe {
            let f = Box::from_raw(ptr.cast::<Box<dyn FnOnce() + Send>>());
            f();
        }
    }
    let job: Box<Box<dyn FnOnce() + Send>> = Box::new(Box::new(f));
    unsafe {
        dispatch_async_f(
            (&raw const _dispatch_main_q).cast(),
            Box::into_raw(job).cast(),
            call,
        );
    }
}
unsafe fn ns(v: &str) -> id {
    l(v, v)
}
unsafe fn text(v: id) -> String {
    if v == nil {
        return String::new();
    }
    let ptr: *const i8 = msg_send![v, UTF8String];
    if ptr.is_null() {
        return String::new();
    }
    CStr::from_ptr(ptr).to_string_lossy().into_owned()
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn option(k: &str, d: &str) -> String {
    let v: id = msg_send![defaults(),stringForKey:ns(k)];
    if v == nil {
        d.into()
    } else {
        text(v)
    }
}
unsafe fn enabled() -> bool {
    let b: BOOL = msg_send![defaults(),boolForKey:ns(ENABLED)];
    b == YES
}
unsafe fn after(action: Sel, seconds: f64) {
    let _: () = msg_send![TARGET.get(),performSelector:action withObject:nil afterDelay:seconds];
}
unsafe fn cancel(action: Sel) {
    let _: () = msg_send![class!(NSObject),cancelPreviousPerformRequestsWithTarget:TARGET.get() selector:action object:nil];
}
fn binary() -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    const USER_PATHS: [&str; 3] = [
        ".local/share/mise/shims/gh",
        ".nix-profile/bin/gh",
        ".local/bin/gh",
    ];
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut candidates: Vec<PathBuf> = GH_PATHS.iter().map(PathBuf::from).collect();
    if let Some(home) = home {
        candidates.extend(USER_PATHS.iter().map(|p| home.join(p)));
    }
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(
            std::env::split_paths(&path)
                .filter(|p| p.is_absolute())
                .map(|p| p.join("gh")),
        );
    }
    candidates.into_iter().find(|p| {
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}
unsafe fn language(vi: &str, en: &str) -> String {
    text(l(vi, en))
}
extern "C" fn check(_: &Object, _: Sel, _: id) {
    unsafe {
        if !enabled() {
            return;
        }
        let org = option(ORG, "").trim().to_owned();
        let base = option(BASE, MAIN).trim().to_owned();
        if org.is_empty() || base.is_empty() {
            return;
        }
        let Some(path) = binary() else {
            STATE.with_borrow_mut(|s| {
                s.problem = Some(language(
                    "Cài gh rồi chạy gh auth login.",
                    "Install gh, then run gh auth login.",
                ))
            });
            panel::refresh();
            return;
        };
        let generation = STATE.with_borrow_mut(|s| {
            if s.checking {
                return None;
            }
            s.checking = true;
            Some(s.generation)
        });
        let Some(generation) = generation else { return };
        panel::refresh();
        std::thread::spawn(move || {
            let result = core::check(&path, &org, &base);
            deliver(move || finish(generation, result))
        });
    }
}
unsafe fn finish(generation: usize, result: Result<Report, String>) {
    STATE.with_borrow_mut(|s| {
        if s.generation != generation {
            return;
        }
        s.checking = false;
        s.checked = true;
        match result {
            Err(e) => s.problem = Some(e),
            Ok(r) => {
                s.problem = if r.organization_missing {
                    Some(language(
                        "Không tìm thấy tổ chức GitHub.",
                        "GitHub organization was not found.",
                    ))
                } else if r.access_uncertain {
                    Some(language(
                        "Kiểm tra quyền truy cập của gh vào tổ chức.",
                        "Check gh access to this organization.",
                    ))
                } else {
                    None
                };
                let saved: id = msg_send![defaults(),stringArrayForKey:ns(WARNED)];
                let mut warned = BTreeSet::new();
                if saved != nil {
                    let n: usize = msg_send![saved, count];
                    for i in 0..n {
                        warned.insert(text(msg_send![saved,objectAtIndex:i]));
                    }
                }
                s.notices.extend(core::notices(&r, &mut warned));
                let array: id = msg_send![class!(NSMutableArray), array];
                for k in warned {
                    let _: () = msg_send![array,addObject:ns(&k)];
                }
                let _: () = msg_send![defaults(),setObject:array forKey:ns(WARNED)];
                s.report = r;
            }
        }
    });
    panel::refresh();
    show_next();
}
unsafe fn show_next() {
    let next = STATE.with_borrow_mut(|s| {
        if s.current.is_some() {
            return None;
        }
        let p = s.notices.pop_front()?;
        s.current = Some(p.clone());
        Some(p)
    });
    if let Some(p) = next {
        let base = option(BASE, MAIN);
        let detail = format!(
            "{} #{} · {}",
            p.repository
                .name
                .rsplit('/')
                .next()
                .unwrap_or(&p.repository.name),
            p.number,
            p.title
        );
        focus::show_pr_alert(
            l(
                &format!("PR vào nhầm nhánh · {}", p.base),
                &format!("Wrong base · {}", p.base),
            ),
            ns(&detail),
            l(&format!("Đổi sang {base}"), &format!("Move to {base}")),
            TARGET.get(),
            NOTICE,
        );
        after(sel!(nextNotice:), NOTICE);
    }
}
extern "C" fn activate_notice(_: &Object, selector: Sel, _: id) {
    unsafe {
        let p = STATE.with_borrow(|s| {
            s.current
                .clone()
                .filter(|p| s.report.wrong.iter().any(|w| w.key() == p.key()))
        });
        let Some(p) = p else { return };
        focus::clear_alert_for(TARGET.get());
        if selector == sel!(moveAlertPR:) {
            move_pr(p)
        } else {
            panel::open_url(&p.url)
        }
    }
}
extern "C" fn next(_: &Object, _: Sel, _: id) {
    unsafe {
        STATE.with_borrow_mut(|s| s.current = None);
        show_next()
    }
}
pub(super) unsafe fn move_pr(p: Pr) {
    if !enabled() {
        return;
    }
    let base = option(BASE, MAIN).trim().to_owned();
    let Some(path) = binary() else { return };
    let key = p.key();
    let generation = STATE.with_borrow_mut(|s| {
        if s.moving.insert(key.clone()) {
            Some(s.generation)
        } else {
            None
        }
    });
    let Some(generation) = generation else { return };
    panel::refresh();
    std::thread::spawn(move || {
        let result = core::retarget(&path, &p, &base);
        deliver(move || {
            let valid = STATE.with_borrow_mut(|s| {
                if s.generation != generation {
                    return false;
                }
                s.moving.remove(&key);
                match &result {
                    Ok(()) => s.report.wrong.retain(|p| p.key() != key),
                    Err(e) => s.problem = Some(e.clone()),
                };
                true
            });
            if valid {
                panel::refresh();
                focus::show_alert(
                    if result.is_ok() {
                        l("Đã đổi nhánh nền", "Base branch changed")
                    } else {
                        l("Chưa đổi được nhánh nền", "Couldn't change the base")
                    },
                    ns(&result.err().unwrap_or(base)),
                    SYMBOL,
                    nil,
                    sel!(showWatcher:),
                    6.,
                );
            }
        })
    });
}
extern "C" fn wake(_: &Object, _: Sel, _: id) {
    unsafe {
        if enabled() {
            after(sel!(checkWatcher:), WAKE)
        }
    }
}
unsafe fn schedule() {
    focus::clear_alert_for(TARGET.get());
    let prev = TIMER.replace(nil);
    if prev != nil {
        let _: () = msg_send![prev, invalidate];
        let _: () = msg_send![prev, release];
    }
    cancel(sel!(checkWatcher:));
    cancel(sel!(nextNotice:));
    STATE.with_borrow_mut(|s| {
        let generation = s.generation.wrapping_add(1);
        *s = State {
            generation,
            ..Default::default()
        };
    });
    if enabled() {
        let t: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:INTERVAL target:TARGET.get() selector:sel!(checkWatcher:) userInfo:nil repeats:YES];
        let _: () = msg_send![t,setTolerance:TOLERANCE];
        TIMER.set(msg_send![t, retain]);
        after(sel!(checkWatcher:), START);
    }
}
pub(crate) unsafe fn start() {
    if TARGET.get() != nil {
        return;
    }
    let mut d = ClassDecl::new("RoostPRWatch", class!(NSObject)).unwrap();
    for (sel, method) in [
        (
            sel!(checkWatcher:),
            check as extern "C" fn(&Object, Sel, id),
        ),
        (sel!(wakeWatcher:), wake),
        (sel!(nextNotice:), next),
        (sel!(showWatcher:), panel::show),
        (sel!(openAlertPR:), activate_notice),
        (sel!(moveAlertPR:), activate_notice),
        (sel!(watchToggle:), panel::toggle),
        (sel!(controlTextDidChange:), panel::edit),
        (sel!(openWatcherPR:), panel::open),
        (sel!(moveWatcherPR:), panel::retarget),
    ] {
        d.add_method(sel, method);
    }
    let t: id = msg_send![d.register(), new];
    TARGET.set(t);
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let nc: id = msg_send![ws, notificationCenter];
    let _: () = msg_send![nc,addObserver:t selector:sel!(wakeWatcher:) name:ns("NSWorkspaceDidWakeNotification") object:nil];
    schedule();
}
pub(crate) unsafe fn menu(menu: id) {
    start();
    let item: id = msg_send![menu,addItemWithTitle:l("Theo dõi nhánh nền PR…","PR base watcher…") action:sel!(showWatcher:) keyEquivalent:ns("")];
    let _: () = msg_send![item,setTarget:TARGET.get()];
}
