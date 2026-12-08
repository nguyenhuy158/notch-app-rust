use super::*;
use std::{collections::BTreeMap, fs, os::unix::fs::MetadataExt, path::Path};
const PROC: &str = "/proc";
const EXECUTABLE: &str = "exe";
const WRAPPERS: [&str; 9] = [
    "notch", "env", "sh", "bash", "flatpak", "snap", "python", "python3", "gio",
];
#[link(name = "gio-2.0")]
extern "C" {
    fn g_app_info_get_all() -> *mut List;
    fn g_app_info_get_executable(app: Obj) -> Str;
    fn g_app_info_get_display_name(app: Obj) -> Str;
    fn g_app_info_should_show(app: Obj) -> Int;
}
unsafe fn text<'a>(s: Str) -> Option<&'a str> {
    (!s.is_null())
        .then(|| std::ffi::CStr::from_ptr(s).to_str().ok())
        .flatten()
}
#[derive(Clone)]
pub(super) struct App {
    pub name: String,
    pub pid: i32,
    start: u64,
}
fn started(pid: i32) -> Option<u64> {
    const START_AFTER_COMM: usize = 19;
    let stat = fs::read_to_string(Path::new(PROC).join(pid.to_string()).join("stat")).ok()?;
    let fields = stat.rsplit_once(')')?.1;
    fields
        .split_whitespace()
        .nth(START_AFTER_COMM)?
        .parse()
        .ok()
}
pub(super) unsafe fn running() -> Vec<App> {
    let mut names = BTreeMap::new();
    let list = g_app_info_get_all();
    let mut entry = list;
    while let Some(node) = entry.as_ref() {
        let app = node.data;
        if g_app_info_should_show(app) != FALSE {
            if let (Some(exec), Some(name)) = (
                text(g_app_info_get_executable(app)),
                text(g_app_info_get_display_name(app)),
            ) {
                if let Some(key) = Path::new(exec).file_name().and_then(|n| n.to_str()) {
                    if !WRAPPERS.contains(&key) {
                        names
                            .entry(key.to_owned())
                            .or_insert_with(|| name.to_owned());
                    }
                }
            }
        }
        g_object_unref(app);
        entry = node.next;
    }
    g_list_free(list);
    let uid = libc::geteuid();
    let mut apps = Vec::new();
    for d in fs::read_dir(PROC).into_iter().flatten().flatten() {
        let Some(pid) = d.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else {
            continue;
        };
        if pid == std::process::id() as i32 || !d.metadata().is_ok_and(|m| m.uid() == uid) {
            continue;
        }
        let Some(exe) = fs::read_link(d.path().join(EXECUTABLE)).ok() else {
            continue;
        };
        if let Some((name, start)) = exe
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|key| names.get(key))
            .zip(started(pid))
        {
            apps.push(App {
                name: name.clone(),
                pid,
                start,
            });
        }
    }
    apps.sort_by(|a, b| (&a.name, a.pid).cmp(&(&b.name, b.pid)));
    apps.dedup_by(|a, b| a.name == b.name);
    apps
}
#[cfg(target_os = "linux")]
pub(super) fn watch(app: &App) -> Option<std::os::fd::OwnedFd> {
    use std::os::fd::FromRawFd;
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, app.pid, 0) as i32 };
    if fd < 0 {
        return None;
    }
    let fd = unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) };
    (started(app.pid) == Some(app.start)).then_some(fd)
}
#[cfg(not(target_os = "linux"))]
pub(super) fn watch(app: &App) -> Option<std::os::fd::OwnedFd> {
    let _ = app.start;
    None
}
