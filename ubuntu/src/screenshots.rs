mod clipboard;
use crate::gtk::*;
use crate::shelf::state_file;
use std::collections::HashSet;
use std::ffi::{CStr, CString, OsStr};
use std::fs;
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::SystemTime;

const SETTING: &str = "notch/import-screenshots";
const PICTURES: i32 = 4;
const DEFAULT_PICTURES: &str = "Pictures";
const SCREENSHOTS: &str = "Screenshots";
const WATCH_MOVES: i32 = 1 << 3;
const CHANGES_DONE: i32 = 1;
const DELETED: i32 = 2;
const CREATED: i32 = 3;
const RENAMED: i32 = 8;
const MOVED_IN: i32 = 9;
const MOVED_OUT: i32 = 10;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG: &[u8] = b"\xff\xd8\xff";
const HEADER_SIZE: usize = 12;
const DIRECTORY_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;
#[link(name = "glib-2.0")]
extern "C" {
    fn g_get_user_special_dir(kind: i32) -> Str;
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_file_monitor_directory(file: Obj, flags: i32, cancel: Obj, err: *mut Obj) -> Obj;
    fn g_file_monitor_cancel(monitor: Obj) -> i32;
}

pub fn enabled() -> bool {
    state_file(SETTING).is_ok_and(|p| p.is_file())
}
pub fn persist(on: bool) -> io::Result<()> {
    let p = state_file(SETTING)?;
    if on {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(DIRECTORY_MODE)
            .create(p.parent().unwrap())?;
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(FILE_MODE)
            .open(p)?;
    } else if let Err(err) = fs::remove_file(p) {
        if err.kind() != io::ErrorKind::NotFound {
            return Err(err);
        }
    }
    Ok(())
}
pub(crate) fn pictures() -> Option<PathBuf> {
    unsafe {
        let raw = g_get_user_special_dir(PICTURES);
        if !raw.is_null() {
            let path = PathBuf::from(OsStr::from_bytes(CStr::from_ptr(raw).to_bytes()));
            if path.is_absolute() {
                return Some(path);
            }
        }
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join(DEFAULT_PICTURES))
    }
}
unsafe fn path_of(file: Obj) -> Option<PathBuf> {
    if file.is_null() {
        return None;
    }
    let raw = g_file_get_path(file);
    if raw.is_null() {
        return None;
    }
    let path = PathBuf::from(OsStr::from_bytes(CStr::from_ptr(raw).to_bytes()));
    g_free(raw.cast());
    Some(path)
}
fn image_name(path: &Path) -> bool {
    if path
        .file_name()
        .is_some_and(|n| n.as_bytes().starts_with(b"."))
    {
        return false;
    }
    path.extension().and_then(OsStr::to_str).is_some_and(|ext| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "webp"
        )
    })
}
#[derive(Debug, PartialEq)]
enum ImageState {
    Ignore,
    Writing,
    Ready,
}
fn image_state(path: &Path) -> ImageState {
    if !image_name(path) {
        return ImageState::Ignore;
    }
    let Ok(mut file) = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    else {
        return ImageState::Ignore;
    };
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return ImageState::Ignore;
    }
    let mut header = [0; HEADER_SIZE];
    let Ok(n) = file.read(&mut header) else {
        return ImageState::Ignore;
    };
    let header = &header[..n];
    if header.starts_with(PNG)
        || header.starts_with(JPEG)
        || (header.starts_with(b"RIFF") && header.get(8..12) == Some(b"WEBP"))
    {
        ImageState::Ready
    } else if PNG.starts_with(header)
        || JPEG.starts_with(header)
        || (n < HEADER_SIZE && (b"RIFF".starts_with(header) || header.starts_with(b"RIFF")))
    {
        ImageState::Writing
    } else {
        ImageState::Ignore
    }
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
pub struct Watch {
    _clipboard: Option<clipboard::Subscription>,
    target: PathBuf,
    watched: PathBuf,
    monitor: Option<Monitor>,
    enabled_at: SystemTime,
    pending: HashSet<PathBuf>,
}
impl Watch {
    pub unsafe fn start() -> Option<Self> {
        let target = pictures()?.join(SCREENSHOTS);
        let mut w = Self {
            _clipboard: clipboard::Subscription::start(),
            target,
            watched: PathBuf::new(),
            monitor: None,
            enabled_at: SystemTime::now(),
            pending: HashSet::new(),
        };
        w.attach().then_some(w)
    }
    unsafe fn attach(&mut self) -> bool {
        let Some(dir) = self.target.ancestors().find(|dir| dir.is_dir()) else {
            return false;
        };
        let Ok(raw) = CString::new(dir.as_os_str().as_bytes()) else {
            return false;
        };
        let file = g_file_new_for_path(raw.as_ptr());
        let monitor = g_file_monitor_directory(file, WATCH_MOVES, null_mut(), null_mut());
        g_object_unref(file);
        if monitor.is_null() {
            return false;
        }
        self.watched = dir.to_owned();
        self.monitor = Some(Monitor(monitor));
        self.pending.clear();
        signal!(monitor, "changed", changed);
        true
    }
    fn completed(&mut self, path: PathBuf) -> Option<PathBuf> {
        if path.parent() != Some(self.target.as_path()) {
            return None;
        }
        match image_state(&path) {
            ImageState::Ready => Some(path),
            ImageState::Writing => {
                self.pending.insert(path);
                None
            }
            ImageState::Ignore => None,
        }
    }
    unsafe fn event(
        &mut self,
        source: Obj,
        file: PathBuf,
        other: Option<PathBuf>,
        kind: i32,
    ) -> Vec<PathBuf> {
        if self.monitor.as_ref().map(|m| m.0) != Some(source) {
            return vec![];
        }
        let target_changed = self.target.starts_with(&file)
            || other.as_ref().is_some_and(|p| self.target.starts_with(p));
        if target_changed && matches!(kind, CREATED | DELETED | RENAMED | MOVED_IN | MOVED_OUT) {
            let was_missing = self.watched != self.target;
            if self.attach() && was_missing && self.watched == self.target {
                let mut ready = Vec::new();
                if let Ok(entries) = fs::read_dir(&self.target) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if image_name(&p)
                            && p.symlink_metadata().is_ok_and(|m| {
                                m.is_file() && m.modified().is_ok_and(|t| t >= self.enabled_at)
                            })
                        {
                            ready.extend(self.completed(p));
                        }
                    }
                }
                return ready;
            }
            return vec![];
        }
        if self.watched != self.target {
            return vec![];
        }
        let path = match kind {
            CREATED => {
                if image_name(&file) {
                    self.pending.insert(file);
                }
                return vec![];
            }
            CHANGES_DONE => {
                if !self.pending.remove(&file) {
                    return vec![];
                }
                file
            }
            RENAMED => {
                self.pending.remove(&file);
                let Some(new) = other else { return vec![] };
                new
            }
            MOVED_IN => file,
            DELETED | MOVED_OUT => {
                self.pending.remove(&file);
                return vec![];
            }
            _ => return vec![],
        };
        self.completed(path).into_iter().collect()
    }
}
unsafe extern "C" fn changed(source: Obj, file: Obj, other: Obj, kind: i32, _: Obj) {
    let (Some(u), Some(path)) = (crate::ui(), path_of(file)) else {
        return;
    };
    let items = u
        .files
        .watcher
        .borrow_mut()
        .as_mut()
        .map(|w| w.event(source, path, path_of(other), kind))
        .unwrap_or_default();
    if !items.is_empty() {
        crate::shelf_ui::add_paths(u, items);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_named_regular_images() {
        let root =
            std::env::temp_dir().join(format!("notch-screenshot-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let png = root.join("capture.PNG");
        fs::write(&png, PNG).unwrap();
        assert_eq!(image_state(&png), ImageState::Ready);
        fs::write(root.join("partial.png"), &PNG[..2]).unwrap();
        assert_eq!(image_state(&root.join("partial.png")), ImageState::Writing);
        for (name, bytes) in [
            ("fake.png", b"text".as_slice()),
            (".writing.png", PNG),
            ("capture.txt", PNG),
        ] {
            let p = root.join(name);
            fs::write(&p, bytes).unwrap();
            assert_eq!(image_state(&p), ImageState::Ignore);
        }
        let link = root.join("link.png");
        std::os::unix::fs::symlink(&png, &link).unwrap();
        assert_eq!(image_state(&link), ImageState::Ignore);
        fs::remove_dir_all(root).unwrap();
    }
}
