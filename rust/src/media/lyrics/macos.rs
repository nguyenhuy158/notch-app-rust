use super::source::{plain, Line, Song};
use std::{ffi::c_void, path::PathBuf, process::Command};
const CACHE_DIR: &str = "Library/Application Support/Roost/lyrics";
const MUSIC: &str = "com.apple.Music";
const SPOTIFY: &str = "com.spotify.client";
const YOUTUBE: [&str; 2] = [
    "com.github.th-ch.youtube-music",
    "com.github.th-ch.pear-desktop",
];
const BROWSERS: [&str; 15] = [
    "com.google.Chrome",
    "com.google.Chrome.beta",
    "com.google.Chrome.canary",
    "org.chromium.Chromium",
    "com.apple.Safari",
    "com.apple.SafariTechnologyPreview",
    "company.thebrowser.Browser",
    "company.thebrowser.dia",
    "com.microsoft.edgemac",
    "com.brave.Browser",
    "com.vivaldi.Vivaldi",
    "com.operasoftware.Opera",
    "org.mozilla.firefox",
    "app.zen-browser.zen",
    "com.kagi.kagimacOS",
];
const APPS: [&str; 3] = [
    "com.google.Chrome.app.",
    "com.apple.Safari.WebApp",
    "com.microsoft.edgemac.app.",
];
const MUSIC_SCRIPT: &str = r#"on run argv
if application id "com.apple.Music" is not running then return ""
tell application id "com.apple.Music"
set t to current track
if (name of t as text) is (item 1 of argv) and (artist of t as text) is (item 2 of argv) then return lyrics of t as text
end tell
return ""
end run"#;
impl Song {
    pub fn supported(&self) -> bool {
        self.seconds > 0
            && !self.title.is_empty()
            && (self.source == MUSIC
                || self.source == SPOTIFY
                || self.youtube_app
                || YOUTUBE.contains(&self.source.as_str())
                || (!self.artist.is_empty()
                    && !self.album.is_empty()
                    && (BROWSERS.contains(&self.source.as_str())
                        || APPS.iter().any(|s| self.source.starts_with(s)))))
    }
}
pub(super) fn cache_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(CACHE_DIR))
}
pub(super) fn filename(key: &str) -> String {
    extern "C" {
        fn CC_SHA256(data: *const c_void, len: u32, md: *mut u8) -> *mut u8;
    }
    let mut b = [0u8; 32];
    unsafe {
        CC_SHA256(key.as_ptr().cast(), key.len() as u32, b.as_mut_ptr());
    }
    let name: String = b[..12].iter().map(|x| format!("{x:02x}")).collect();
    name + ".json"
}
pub(super) fn embedded(s: &Song) -> Option<Vec<Line>> {
    if s.source != MUSIC {
        return None;
    }
    let x = Command::new("/usr/bin/osascript")
        .args(["-e", MUSIC_SCRIPT, "--", &s.title, &s.artist])
        .output()
        .ok()?;
    let text = String::from_utf8(x.stdout).ok()?;
    (x.status.success() && !text.trim().is_empty()).then(|| plain(text.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_tracks_need_album_metadata() {
        let mut s = Song {
            title: "Track".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            source: MUSIC.into(),
            seconds: 100,
            youtube_app: false,
        };
        s.source = "unrelated".into();
        assert!(!s.supported());
        s.source = "com.apple.Safari".into();
        assert!(s.supported());
        s.album.clear();
        assert!(!s.supported());
    }
}
