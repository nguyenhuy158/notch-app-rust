use super::*;
use std::ffi::c_void;
use std::sync::Mutex;

#[path = "../../../shared/codex_usage.rs"]
mod reader;
pub(super) use reader::{date as timestamp, Snapshot};
const SESSIONS: &str = "sessions";
const LATENCY: f64 = 3.;
type Stream = *mut c_void;
type Callback =
    unsafe extern "C" fn(Stream, *mut c_void, usize, *mut c_void, *const u32, *const u64);
#[repr(C)]
struct Context {
    version: isize,
    info: *mut c_void,
    retain: *const c_void,
    release: *const c_void,
    description: *const c_void,
}
#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    fn FSEventStreamCreate(
        alloc: *const c_void,
        callback: Callback,
        ctx: *mut Context,
        paths: id,
        since: u64,
        latency: f64,
        flags: u32,
    ) -> Stream;
    fn FSEventStreamSetDispatchQueue(s: Stream, queue: *const c_void);
    fn FSEventStreamStart(s: Stream) -> u8;
    fn FSEventStreamStop(s: Stream);
    fn FSEventStreamInvalidate(s: Stream);
    fn FSEventStreamRelease(s: Stream);
    static _dispatch_main_q: u8;
}
thread_local! {
 static WATCH:Cell<Stream>=const{Cell::new(std::ptr::null_mut())};
 static PANEL:Cell<bool>=const{Cell::new(false)};
 static EMBEDDED:Cell<bool>=const{Cell::new(false)};
 static ACTIVE:Cell<bool>=const{Cell::new(false)};
 static BUSY:Cell<bool>=const{Cell::new(false)};
 static DIRTY:Cell<bool>=const{Cell::new(false)};
 static TIMER:Cell<id>=const{Cell::new(nil)};
 static STATE:RefCell<Option<Snapshot>>=const{RefCell::new(None)};
}
static RESULT: Mutex<Option<Snapshot>> = Mutex::new(None);
pub(super) fn sessions() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| home().map(|p| p.join(".codex")))
        .map(|p| p.join(SESSIONS))
}
pub(super) fn installed() -> bool {
    sessions().is_some_and(|p| p.is_dir())
}
pub(super) fn snapshot() -> Option<Snapshot> {
    STATE.with_borrow(Clone::clone)
}
unsafe fn reload() {
    if !ACTIVE.get() {
        return;
    }
    if BUSY.replace(true) {
        DIRTY.set(true);
        return;
    }
    let target = panel::target() as usize;
    let path = sessions();
    std::thread::spawn(move || {
        let result = path.and_then(|p| reader::latest(&p, now()));
        *RESULT.lock().unwrap() = result;
        let pool: id = msg_send![class!(NSAutoreleasePool), new];
        let _: () = msg_send![target as id,performSelectorOnMainThread:sel!(codexReady:) withObject:nil waitUntilDone:NO];
        let _: () = msg_send![pool, drain];
    });
}
unsafe extern "C" fn changed(
    _: Stream,
    _: *mut c_void,
    _: usize,
    _: *mut c_void,
    _: *const u32,
    _: *const u64,
) {
    reload();
}
pub(super) unsafe fn start() {
    PANEL.set(true);
    sync()
}
pub(super) unsafe fn stop() {
    PANEL.set(false);
    sync()
}
pub(super) unsafe fn embedded(visible: bool) {
    EMBEDDED.set(visible);
    sync()
}
unsafe fn sync() {
    if PANEL.get() || EMBEDDED.get() {
        activate()
    } else {
        deactivate()
    }
}
unsafe fn activate() {
    if ACTIVE.replace(true) {
        return;
    }
    reload();
    let Some(path) = sessions().filter(|p| p.is_dir()) else {
        return;
    };
    let urls: id = msg_send![class!(NSArray),arrayWithObject:ns(&path.to_string_lossy())];
    let mut ctx: Context = std::mem::zeroed();
    let watch = FSEventStreamCreate(
        std::ptr::null(),
        changed,
        &mut ctx,
        urls,
        u64::MAX,
        LATENCY,
        0,
    );
    if !watch.is_null() {
        FSEventStreamSetDispatchQueue(watch, (&raw const _dispatch_main_q).cast());
        if FSEventStreamStart(watch) != 0 {
            WATCH.set(watch)
        } else {
            FSEventStreamInvalidate(watch);
            FSEventStreamRelease(watch);
        }
    }
}
unsafe fn cancel_timer() {
    let timer = TIMER.replace(nil);
    if timer != nil {
        let _: () = msg_send![timer, invalidate];
        let _: () = msg_send![timer, release];
    }
}
pub(super) unsafe fn deactivate() {
    ACTIVE.set(false);
    DIRTY.set(false);
    cancel_timer();
    let watch = WATCH.replace(std::ptr::null_mut());
    if !watch.is_null() {
        FSEventStreamStop(watch);
        FSEventStreamInvalidate(watch);
        FSEventStreamRelease(watch);
    }
}
pub(super) extern "C" fn close(_: &Object, _: Sel, _: id) {
    unsafe { stop() }
}
pub(super) extern "C" fn ready(_: &Object, _: Sel, _: id) {
    unsafe {
        BUSY.set(false);
        let state = RESULT.lock().unwrap().take();
        if !ACTIVE.get() {
            return;
        }
        if state.is_some() {
            STATE.replace(state);
        }
        redraw();
        if DIRTY.replace(false) {
            reload();
        }
    }
}
pub(super) extern "C" fn expired(_: &Object, _: Sel, _: id) {
    unsafe { redraw() }
}
unsafe fn redraw() {
    cancel_timer();
    let at = now();
    let next = snapshot().and_then(|s| {
        [s.five_hour, s.weekly]
            .into_iter()
            .flatten()
            .filter(|l| l.current(at) > 0.)
            .map(|l| l.reset - at)
            .min_by(f64::total_cmp)
    });
    if let Some(delay) = next {
        let timer: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:delay target:panel::target() selector:sel!(codexExpired:) userInfo:nil repeats:NO];
        TIMER.set(msg_send![timer, retain]);
    }
    panel::draw();
    super::embedded::draw();
}
