use super::*;
use std::{
    collections::HashMap,
    fs::{File, Metadata},
    os::fd::AsRawFd,
    os::unix::fs::MetadataExt,
};
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct FileId {
    device: u64,
    inode: u64,
    birth_nanos: u128,
}
impl FileId {
    fn new(m: Metadata) -> Self {
        Self {
            device: m.dev(),
            inode: m.ino(),
            birth_nanos: m
                .created()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos()),
        }
    }
    pub(super) fn at(p: &Path) -> Option<Self> {
        fs::symlink_metadata(p).ok().map(Self::new)
    }
    pub(super) fn parse(raw: &[u8]) -> Option<Option<Self>> {
        if raw.is_empty() {
            return Some(None);
        }
        let mut fields = std::str::from_utf8(raw).ok()?.split(',');
        let id = Self {
            device: fields.next()?.parse().ok()?,
            inode: fields.next()?.parse().ok()?,
            birth_nanos: fields.next()?.parse().ok()?,
        };
        fields.next().is_none().then_some(Some(id))
    }
    pub(super) fn encode(self) -> String {
        format!("{},{},{}", self.device, self.inode, self.birth_nanos)
    }
}
#[derive(Default)]
pub(super) struct Locations(HashMap<PathBuf, File>);
impl Locations {
    pub(super) fn resolve(&self, e: &Entry, scan: bool) -> Option<PathBuf> {
        let id = e.identity?;
        if FileId::at(&e.path) == Some(id) {
            return None;
        }
        if let Some(file) = self.0.get(&e.path) {
            let path = fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok();
            if let Some(p) = path.filter(|p| FileId::at(p) == Some(id)) {
                return Some(p);
            }
        }
        if !scan {
            return None;
        }
        let mut matches = fs::read_dir(e.path.parent()?)
            .ok()?
            .flatten()
            .map(|d| d.path())
            .filter(|p| FileId::at(p) == Some(id));
        let path = matches.next()?;
        matches.next().is_none().then_some(path)
    }
    pub(super) fn sync(&mut self, entries: &[Entry]) {
        self.0.retain(|p, f| {
            entries.iter().any(|e| e.path == *p) && f.metadata().is_ok_and(|m| m.nlink() > 0)
        });
        for e in entries {
            if self.0.contains_key(&e.path) {
                continue;
            }
            #[cfg(target_os = "linux")]
            let handle = File::options()
                .read(true)
                .custom_flags(libc::O_PATH | libc::O_NOFOLLOW)
                .open(&e.path);
            #[cfg(not(target_os = "linux"))]
            let handle = File::open(&e.path);
            if let Ok(f) = handle {
                if f.metadata().ok().map(FileId::new) == e.identity {
                    self.0.insert(e.path.clone(), f);
                }
            }
        }
    }
}
