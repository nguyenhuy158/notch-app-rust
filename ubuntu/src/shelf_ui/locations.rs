use super::*;
use std::collections::{HashMap, HashSet};
const WATCH_MOVES: Int = 1 << 3;
const DELETED: Int = 2;
const MOVED: Int = 7;
const RENAMED: Int = 8;
const MOVED_OUT: Int = 10;
#[link(name = "gio-2.0")]
extern "C" {
    fn g_file_monitor_directory(file: Obj, flags: Int, cancel: Obj, error: *mut Obj) -> Obj;
    fn g_file_monitor_cancel(monitor: Obj) -> Int;
}
struct Monitor(Obj);
impl Drop for Monitor {
    fn drop(&mut self) {
        unsafe {
            g_file_monitor_cancel(self.0);
            g_object_unref(self.0);
        }
    }
}
#[derive(Default)]
pub(super) struct Watch(HashMap<PathBuf, Monitor>);
impl Watch {
    pub(super) unsafe fn sync(&mut self, paths: impl Iterator<Item = PathBuf>) {
        let dirs: HashSet<_> = paths
            .filter_map(|p| p.parent().map(Path::to_path_buf))
            .collect();
        self.0.retain(|p, _| dirs.contains(p));
        for dir in dirs {
            if self.0.contains_key(&dir) {
                continue;
            }
            let Ok(raw) = CString::new(dir.as_os_str().as_bytes()) else {
                continue;
            };
            let file = g_file_new_for_path(raw.as_ptr());
            let mon = g_file_monitor_directory(file, WATCH_MOVES, null_mut(), null_mut());
            g_object_unref(file);
            if !mon.is_null() {
                signal!(mon, "changed", changed);
                self.0.insert(dir, Monitor(mon));
            }
        }
    }
}
unsafe extern "C" fn changed(_: Obj, source: Obj, _: Obj, event: Int, _: Obj) {
    if matches!(event, DELETED | MOVED | RENAMED | MOVED_OUT) {
        if let Some(u) = ui() {
            if source.is_null() {
                return;
            }
            let raw = g_file_get_path(source);
            if raw.is_null() {
                return;
            }
            let path = Path::new(std::ffi::OsStr::from_bytes(CStr::from_ptr(raw).to_bytes()));
            let relevant = u
                .files
                .data
                .borrow()
                .as_ref()
                .is_some_and(|s| s.entries.iter().any(|e| e.path.starts_with(path)));
            g_free(raw.cast());
            if relevant {
                refresh(u);
            }
        }
    }
}
pub(super) unsafe fn refresh(u: &Ui) {
    let result = u
        .files
        .data
        .borrow_mut()
        .as_mut()
        .map(|s| s.relocate(false));
    if matches!(result, Some(Ok(true))) {
        draw_files(u);
    }
    if matches!(result, Some(Err(_))) {
        notice(u, "Could not save the new file location.");
    }
}
