mod key;
#[path = "../../shared/chirp.rs"]
mod model;
mod panel;
use cocoa::base::{id, nil, BOOL, NO, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
use model::Offline;
use objc::{
    class,
    declare::ClassDecl,
    msg_send,
    runtime::{Object, Sel},
    sel, sel_impl,
};
use std::{
    cell::Cell,
    ffi::CStr,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
const SERVER: &str = "chirp.url";
const HAS_TOKEN: &str = "chirp.hasToken";
const STORE: &str = "chirp.cache";
const REFRESH: f64 = 1800.;
const COOLDOWN: Duration = Duration::from_secs(120);
struct State {
    cache: Offline,
    path: PathBuf,
    base: String,
    connected: bool,
    busy: bool,
    again: bool,
    last: Option<Instant>,
    status: String,
}
static STATE: OnceLock<Mutex<State>> = OnceLock::new();
thread_local! {static TARGET:Cell<id>=const{Cell::new(nil)};static TIMER:Cell<id>=const{Cell::new(nil)};}
fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.get().unwrap().lock().unwrap()
}
unsafe fn ns(s: &str) -> id {
    let v = NSString::alloc(nil).init_str(s);
    msg_send![v, autorelease]
}
unsafe fn s(value: id) -> String {
    if value == nil {
        return String::new();
    }
    let p: *const std::ffi::c_char = msg_send![value, UTF8String];
    if p.is_null() {
        String::new()
    } else {
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn pref(k: &str) -> String {
    s(msg_send![defaults(),stringForKey:ns(k)])
}
pub(crate) unsafe fn mark(due: bool) -> id {
    thread_local! {static IMAGES:Cell<[id;2]>=const{Cell::new([nil;2])};}
    let index = usize::from(due);
    let mut images = IMAGES.get();
    if images[index] == nil {
        let bytes: &[u8] = if due {
            include_bytes!("../../Resources/Chirp/due.png")
        } else {
            include_bytes!("../../Resources/Chirp/empty.png")
        };
        let data: id = msg_send![class!(NSData),dataWithBytes:bytes.as_ptr() length:bytes.len()];
        let image: id = msg_send![class!(NSImage), alloc];
        let image: id = msg_send![image,initWithData:data];
        let _: () = msg_send![image,setSize:NSSize::new(15.,11.)];
        images[index] = image;
        IMAGES.set(images);
    }
    images[index]
}
pub fn connected() -> bool {
    STATE.get().is_some_and(|m| m.lock().unwrap().connected)
}
pub fn summary() -> Option<(u32, u32)> {
    let s = STATE.get()?.lock().ok()?;
    s.cache
        .summary
        .as_ref()
        .filter(|_| s.connected)
        .map(|v| (v.due, v.streak))
}
unsafe fn cache_path() -> PathBuf {
    let fm: id = msg_send![class!(NSFileManager), defaultManager];
    let paths: id = msg_send![fm,URLsForDirectory:14usize inDomains:1usize];
    let first: id = msg_send![paths, firstObject];
    PathBuf::from(s(msg_send![first, path]))
        .join("Notch")
        .join("Chirp")
}
unsafe fn stamp() -> String {
    let date: id = msg_send![class!(NSDate), date];
    let fmt: id = msg_send![class!(NSISO8601DateFormatter), new];
    let str = s(msg_send![fmt,stringFromDate:date]);
    let _: () = msg_send![fmt, release];
    str
}
pub unsafe fn start() {
    let token: BOOL = msg_send![defaults(),boolForKey:ns(HAS_TOKEN)];
    let path = cache_path().join(pref(STORE)).join("chirp.json");
    let loaded = model::load(&path);
    let base = pref(SERVER);
    let _ = STATE.set(Mutex::new(State {
        cache: loaded.as_ref().ok().cloned().unwrap_or_default(),
        status: loaded.err().map_or(String::new(), |_| {
            "Could not read the offline cache.".into()
        }),
        path,
        base: if base.is_empty() {
            model::DEFAULT_URL.into()
        } else {
            base
        },
        connected: token == YES,
        busy: false,
        again: false,
        last: None,
    }));
    let mut c = ClassDecl::new("NotchChirpController", class!(NSObject)).unwrap();
    for (method, f) in [
        (sel!(chirpSync:), tick as extern "C" fn(&Object, Sel, id)),
        (sel!(chirpFinished:), finished),
        (sel!(chirpReaction:), panel::reaction_ended),
        (sel!(chirpAct:), panel::act),
    ] {
        c.add_method(method, f);
    }
    TARGET.set(msg_send![c.register(), new]);
    if connected() {
        let _: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:6f64 target:TARGET.get() selector:sel!(chirpSync:) userInfo:nil repeats:NO];
    }
}
extern "C" fn tick(_: &Object, _: Sel, _: id) {
    unsafe {
        sync(true);
    }
}
extern "C" fn finished(_: &Object, _: Sel, _: id) {
    unsafe {
        if let Some(st) = STATE.get() {
            let st = st.lock().unwrap();
            let _: () =
                msg_send![defaults(),setBool:if st.connected{YES}else{NO} forKey:ns(HAS_TOKEN)];
            if st.connected {
                let _: () = msg_send![defaults(),setObject:ns(&st.base) forKey:ns(SERVER)];
                if let Some(directory) = st
                    .path
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|p| p.to_str())
                {
                    let _: () = msg_send![defaults(),setObject:ns(directory) forKey:ns(STORE)];
                }
            }
        }
        if TIMER.get() != nil {
            let _: () = msg_send![TIMER.get(), invalidate];
            let _: () = msg_send![TIMER.get(), release];
            TIMER.set(nil);
        }
        if connected() {
            TIMER.set(msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:REFRESH target:TARGET.get() selector:sel!(chirpSync:) userInfo:nil repeats:NO]);
            let _: id = msg_send![TIMER.get(), retain];
            let _: () = msg_send![TIMER.get(),setTolerance:120f64];
        }
        panel::draw();
        crate::actions::refresh();
        crate::wings::choices::refresh();
        let again = std::mem::take(&mut state().again);
        if again {
            sync(true);
        }
    }
}
fn notify(target: usize) {
    unsafe {
        let pool: id = msg_send![class!(NSAutoreleasePool), new];
        let _: () = msg_send![target as id,performSelectorOnMainThread:sel!(chirpFinished:) withObject:nil waitUntilDone:NO];
        let _: () = msg_send![pool, drain];
    }
}
pub unsafe fn sync(force: bool) {
    if !connected() {
        return;
    }
    let mut st = state();
    if st.busy || (!force && st.last.is_some_and(|t| t.elapsed() < COOLDOWN)) {
        return;
    }
    st.busy = true;
    st.status.clear();
    let (base, mut snapshot, initial) = (st.base.clone(), st.cache.clone(), st.cache.queue.clone());
    let target = TARGET.get() as usize;
    drop(st);
    std::thread::spawn(move || {
        let res = key::read().and_then(|t| {
            model::synchronize(&base, &t, &mut snapshot, |next| {
                let mut st = state();
                let mut merged = next.clone();
                for review in st.cache.queue.iter().filter(|r| !initial.contains(r)) {
                    if !merged.answer(
                        review.card_id,
                        review.remembered,
                        review.reviewed_at.clone(),
                        review.seconds,
                    ) {
                        merged.queue.push(review.clone());
                    }
                }
                merged.save(&st.path)?;
                st.cache = merged;
                Ok(())
            })
        });
        let mut st = state();
        st.busy = false;
        if let Err(e) = res {
            st.status = e
        } else {
            st.last = Some(Instant::now())
        };
        drop(st);
        notify(target);
    });
}
unsafe fn connect(base: String, token: String) {
    if token.is_empty() || state().busy {
        return;
    }
    if let Err(e) = model::endpoint(&base, "/settings") {
        state().status = e;
        panel::draw();
        return;
    }
    let uuid: id = msg_send![class!(NSUUID), UUID];
    let folder = s(msg_send![uuid, UUIDString]);
    let path = cache_path().join(folder).join("chirp.json");
    let target = TARGET.get() as usize;
    state().busy = true;
    panel::draw();
    std::thread::spawn(move || {
        let mut offline = Offline::default();
        let result = model::synchronize(&base, &token, &mut offline, |new| new.save(&path))
            .and_then(|_| key::write(Some(&token)));
        let mut st = state();
        st.busy = false;
        if let Err(e) = result {
            st.status = e
        } else {
            st.base = base;
            st.path = path;
            st.cache = offline;
            st.connected = true;
            st.status.clear();
            st.last = Some(Instant::now());
        }
        drop(st);
        notify(target);
    });
}
unsafe fn disconnect() {
    let mut st = state();
    if st.busy {
        return;
    }
    if !st.cache.queue.is_empty() {
        st.status = "Sync pending reviews before disconnecting.".into();
        drop(st);
        panel::draw();
        return;
    }
    st.busy = true;
    drop(st);
    let target = TARGET.get() as usize;
    std::thread::spawn(move || {
        let res = key::write(None);
        let mut st = state();
        st.busy = false;
        if let Err(e) = res {
            st.status = e
        } else {
            st.connected = false;
            st.cache = Offline::default();
            st.status.clear();
            st.last = None;
        }
        drop(st);
        notify(target);
    });
}
pub use panel::{close, install, layout, opened, toggle};
pub(crate) use panel::{draw, menu};
