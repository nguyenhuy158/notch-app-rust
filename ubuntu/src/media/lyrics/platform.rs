use super::source::{Line, Song};
use crate::gtk::{Obj, Str};
use std::{ffi::CStr, path::PathBuf};

const CACHE: &str = "notch/lyrics";
const MPRIS: &str = "org.mpris.MediaPlayer2.";
const SHA256: i32 = 2;
const KEY_HEX_LENGTH: usize = 24;
#[link(name = "glib-2.0")]
extern "C" {
    fn g_compute_checksum_for_data(
        kind: i32,
        bytes: *const u8,
        length: usize,
    ) -> *mut std::ffi::c_char;
    fn g_get_user_cache_dir() -> Str;
    fn g_free(data: Obj);
}
impl Song {
    pub fn supported(&self) -> bool {
        self.source.starts_with(MPRIS)
            && self.seconds > 0
            && !self.artist.trim().is_empty()
            && !self.title.trim().is_empty()
    }
}
pub(super) fn cache_dir() -> Option<PathBuf> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let root = unsafe { CStr::from_ptr(g_get_user_cache_dir()) };
    Some(PathBuf::from(OsStr::from_bytes(root.to_bytes())).join(CACHE))
}
pub(super) fn filename(key: &str) -> String {
    unsafe {
        let digest = g_compute_checksum_for_data(SHA256, key.as_ptr(), key.len());
        let hash = CStr::from_ptr(digest).to_bytes();
        let filename = format!("{}.json", String::from_utf8_lossy(&hash[..KEY_HEX_LENGTH]));
        g_free(digest.cast());
        filename
    }
}
pub(super) fn embedded(_: &Song) -> Option<Vec<Line>> {
    None
}
