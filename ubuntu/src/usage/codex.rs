use super::*;
#[path = "../../../shared/codex_usage.rs"]
pub(super) mod reader;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::{CString, OsStr},
    path::Path,
};

const ROOT: &str = ".codex";
const SESSIONS: &str = "sessions";
const COALESCE_MS: UInt = 250;
const DATE_PARTS: [usize; 3] = [4, 2, 2];
thread_local! {
    static SUBSCRIBERS:Cell<[bool;2]>=const{Cell::new([false;2])};
    static ACTIVE:Cell<bool>=const{Cell::new(false)};
    static EPOCH:Cell<usize>=const{Cell::new(0)};
    static BUSY:Cell<bool>=const{Cell::new(false)};
    static DIRTY:Cell<bool>=const{Cell::new(false)};
    static COALESCE:Cell<UInt>=const{Cell::new(0)};
    static DEADLINE:Cell<UInt>=const{Cell::new(0)};
    static WATCH:RefCell<BTreeMap<PathBuf,Obj>>=RefCell::default();
    static SNAP:RefCell<Option<reader::Snapshot>>=const{RefCell::new(None)};
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_file_monitor_directory(f: Obj, flags: Int, cancel: Obj, err: *mut Obj) -> Obj;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(callback: Idle, data: Obj) -> UInt;
}
pub(super) fn root() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|v| PathBuf::from(v).join(ROOT)))
        .map(|p| p.join(SESSIONS))
}
pub(super) fn installed() -> bool {
    root().is_some_and(|p| p.is_dir())
}
pub(super) fn active() -> bool {
    ACTIVE.get()
}
pub(super) fn snapshot() -> Option<reader::Snapshot> {
    SNAP.with(|s| s.borrow().clone())
}
pub(super) fn limits() -> [Option<store::Limit>; 2] {
    snapshot()
        .map(|s| [s.five_hour, s.weekly])
        .unwrap_or_default()
        .map(|v| {
            v.map(|l| store::Limit {
                used: l.current(time()),
                reset: l.reset,
            })
        })
}
unsafe fn watch(path: &Path) -> bool {
    WATCH.with(|w| {
        let mut monitors = w.borrow_mut();
        if monitors.contains_key(path) {
            return false;
        }
        let Ok(raw) = CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        let f = g_file_new_for_path(raw.as_ptr());
        let mon = g_file_monitor_directory(f, 0, null_mut(), null_mut());
        g_object_unref(f);
        if !mon.is_null() {
            signal!(mon, "changed", event);
            monitors.insert(path.to_path_buf(), mon);
            return true;
        }
        false
    })
}
unsafe extern "C" fn event(_: Obj, file: Obj, _: Obj, _: Int, _: Obj) {
    if !active() || file.is_null() {
        return;
    }
    let raw = g_file_get_path(file);
    if raw.is_null() {
        return;
    }
    let p = PathBuf::from(OsStr::from_bytes(std::ffi::CStr::from_ptr(raw).to_bytes()));
    g_free(raw.cast());
    let Some(base) = root() else { return };
    let Ok(relative) = p.strip_prefix(base) else {
        return;
    };
    let mut components = relative.iter();
    let calendar_path = DATE_PARTS.iter().all(|&n| {
        components.next().map_or(true, |v| {
            let name = v.as_bytes();
            name.len() == n && name.iter().all(u8::is_ascii_digit)
        })
    }) && components.next().is_none();
    if !calendar_path && p.extension() != Some(OsStr::new("jsonl")) {
        return;
    }
    if calendar_path && p.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        watch(&p);
    }
    if COALESCE.get() == 0 {
        COALESCE.set(g_timeout_add(COALESCE_MS, scan, null_mut()));
    }
}
struct ResultData {
    epoch: usize,
    value: Option<reader::Snapshot>,
    directories: BTreeSet<PathBuf>,
}
unsafe extern "C" fn scan(_: Obj) -> Int {
    COALESCE.set(0);
    if !active() {
        return FALSE;
    }
    if BUSY.replace(true) {
        DIRTY.set(true);
        return FALSE;
    }
    let epoch = EPOCH.get();
    let root = root();
    std::thread::spawn(move || {
        let mut directories = BTreeSet::new();
        let value = root.and_then(|p| {
            directories.insert(p.clone());
            for d in reader::recent_days(&p) {
                directories.extend(
                    d.ancestors()
                        .take_while(|a| a.starts_with(&p))
                        .map(Path::to_owned),
                );
            }
            reader::latest(&p, time())
        });
        let result = Box::new(ResultData {
            epoch,
            value,
            directories,
        });
        unsafe {
            g_idle_add(ready, Box::into_raw(result).cast());
        }
    });
    FALSE
}
unsafe extern "C" fn ready(ptr: Obj) -> Int {
    let result = Box::from_raw(ptr.cast::<ResultData>());
    BUSY.set(false);
    if active() && result.epoch == EPOCH.get() {
        if let Some(last) = result.directories.last() {
            WATCH.with(|w| {
                w.borrow_mut().retain(|p, mon| {
                    if p > last || result.directories.contains(p) {
                        return true;
                    }
                    g_file_monitor_cancel(*mon);
                    g_object_unref(*mon);
                    false
                })
            });
        }
        for d in &result.directories {
            if watch(d) {
                DIRTY.set(true);
            }
        }
        SNAP.replace(result.value);
        reschedule();
        panel::refresh();
    }
    if active() && DIRTY.replace(false) {
        scan(null_mut());
    }
    FALSE
}
unsafe fn cancel(source: &'static std::thread::LocalKey<Cell<UInt>>) {
    let id = source.replace(0);
    if id != 0 {
        g_source_remove(id);
    }
}
unsafe fn reschedule() {
    cancel(&DEADLINE);
    let now = time();
    if let Some(next) = limits()
        .iter()
        .flatten()
        .filter(|v| v.reset > now && v.used > 0.)
        .map(|v| v.reset)
        .min_by(f64::total_cmp)
    {
        DEADLINE.set(g_timeout_add(
            ((next - now) * MILLIS).ceil().clamp(1., UInt::MAX as f64) as UInt,
            expired,
            null_mut(),
        ));
    }
}
unsafe extern "C" fn expired(_: Obj) -> Int {
    DEADLINE.set(0);
    reschedule();
    panel::refresh();
    FALSE
}
pub(super) unsafe fn select(on:bool){subscribe(0,on);}
pub(super) unsafe fn embedded(on:bool){subscribe(1,on);}
unsafe fn subscribe(subscriber:usize,on:bool){
    let mut subscribers=SUBSCRIBERS.get();subscribers[subscriber]=on;SUBSCRIBERS.set(subscribers);
    let on=subscribers.into_iter().any(|v|v);
    if ACTIVE.replace(on) == on {
        return;
    }
    EPOCH.set(EPOCH.get().wrapping_add(1));
    if on {
        if let Some(p) = root() {
            watch(&p);
        }
        scan(null_mut());
    } else {
        cancel(&COALESCE);
        cancel(&DEADLINE);
        WATCH.with(|w| {
            for (_, mon) in std::mem::take(&mut *w.borrow_mut()) {
                g_file_monitor_cancel(mon);
                g_object_unref(mon);
            }
        });
        SNAP.replace(None);
        DIRTY.set(false);
    }
}
