use super::platform::{cache_dir, embedded, filename};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const GET: &str = "https://lrclib.net/api/get";
const SEARCH: &str = "https://lrclib.net/api/search";
const AGENT: &str = concat!(
    "Notch/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/nguyenhuy158/notch-app-rust)"
);
const MISS_TTL: Duration = Duration::from_secs(3 * 86_400);
const APPLE_EPOCH: f64 = 978_307_200.;
const LENGTH_MATCH: f64 = 4.;
const SYNC_MATCH: f64 = 10.;
const MAX_BYTES: &str = "2097152";
const VIDEO: [&str; 12] = [
    "official",
    "video",
    "audio",
    "lyric",
    "lyrics",
    "visualizer",
    "mv",
    "m/v",
    "4k",
    "hd",
    "remaster",
    "remastered",
];
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source: String,
    pub seconds: u64,
    #[cfg(target_os = "macos")]
    pub youtube_app: bool,
}
impl Song {
    fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.artist, self.title, self.album, self.seconds
        )
    }
}
#[derive(Debug, PartialEq)]
pub(super) struct Line {
    pub at: Option<f64>,
    pub words: String,
}
pub(super) fn plain(text: &str) -> Vec<Line> {
    text.lines()
        .map(|s| Line {
            at: None,
            words: s.trim().into(),
        })
        .collect()
}
fn lrc(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut offset = 0.;
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some((tag, words)) = rest.strip_prefix('[').and_then(|s| s.split_once(']')) {
            rest = words;
            let Some((m, s)) = tag.split_once(':') else {
                continue;
            };
            if m.eq_ignore_ascii_case("offset") {
                offset = s.trim().parse::<f64>().unwrap_or(0.) / 1000.;
                continue;
            }
            if let (Ok(m), Ok(s)) = (m.parse::<f64>(), s.parse::<f64>()) {
                let t = m * 60. + s;
                if t.is_finite() {
                    times.push(t)
                }
            }
        }
        for t in times {
            let w = rest.trim();
            lines.push(Line {
                at: Some(t),
                words: if w.is_empty() { "♪".into() } else { w.into() },
            });
        }
    }
    lines.sort_by(|a, b| a.at.unwrap().total_cmp(&b.at.unwrap()));
    for l in &mut lines {
        l.at = l.at.map(|x| (x - offset).max(0.))
    }
    lines
}
fn lines(data: &Value) -> Option<Vec<Line>> {
    let synced = data["synced"].as_str().map(lrc).unwrap_or_default();
    if !synced.is_empty() {
        return Some(synced);
    }
    data["plain"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(plain)
}
fn write(path: &Path, value: &Value) {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let Some(dir) = path.parent() else { return };
    if fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .is_err()
    {
        return;
    }
    let tmp = path.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    let Ok(mut f) = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)
    else {
        return;
    };
    let bytes = value.to_string();
    if f.write_all(bytes.as_bytes()).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
    let _ = fs::remove_file(tmp);
}
fn strip_tags(text: &str, remove: impl Fn(&str) -> bool) -> String {
    let mut rest = text;
    let mut out = String::new();
    while let Some(i) = rest.find(['(', '[']) {
        let close = if rest.as_bytes()[i] == b'(' { ')' } else { ']' };
        let Some(j) = rest[i + 1..].find(close) else {
            break;
        };
        let end = i + 1 + j;
        out.push_str(&rest[..i]);
        if !remove(&rest[i + 1..end].to_lowercase()) {
            out.push_str(&rest[i..=end])
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn strip_feat(text: &str) -> String {
    let s = strip_tags(text, |t| {
        t.starts_with("feat") || t.starts_with("ft") || t.starts_with("with ")
    });
    let mut end = s.len();
    for mark in [" feat. ", " ft. ", " Feat. ", " Ft. "] {
        if let Some(i) = s.find(mark) {
            end = end.min(i)
        }
    }
    s[..end].trim().into()
}
fn queries(s: &Song) -> Vec<(String, String)> {
    let mut q = vec![(s.title.clone(), s.artist.clone())];
    let t = strip_feat(&s.title);
    let a = strip_feat(&s.artist);
    let clean = strip_tags(&t, |inner| {
        !inner
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w == "remix")
            && inner
                .split(|c: char| !c.is_alphanumeric() && c != '/')
                .any(|w| VIDEO.contains(&w))
    });
    let channel = a.strip_suffix(" - Topic").unwrap_or(&a).trim().to_owned();
    q.push((t, a));
    q.push((clean, channel));
    q.dedup();
    q
}
type Response = Result<Option<Value>, ()>;
fn http(url: &str, args: &[(&str, &str)]) -> Response {
    let mut command = Command::new("/usr/bin/curl");
    command.args([
        "--disable",
        "--silent",
        "--get",
        "--max-time",
        "8",
        "--max-filesize",
        MAX_BYTES,
        "--user-agent",
        AGENT,
        "--write-out",
        "\n%{http_code}",
    ]);
    for (k, v) in args {
        command.args(["--data-urlencode", &format!("{k}={v}")]);
    }
    let out = command.arg(url).output().map_err(|_| ())?;
    if !out.status.success() {
        return Err(());
    }
    let status = out.stdout.iter().rposition(|&c| c == b'\n').ok_or(())?;
    match &out.stdout[status + 1..] {
        b"404" => Ok(None),
        b"200" => serde_json::from_slice(&out.stdout[..status])
            .map(Some)
            .map_err(|_| ()),
        _ => Err(()),
    }
}
fn cached(item: &Value) -> Option<Value> {
    let value = json!({"synced":item["syncedLyrics"],"plain":item["plainLyrics"]});
    lines(&value).map(|_| value)
}
fn lookup(
    s: &Song,
    fetch: &impl Fn(&str, &[(&str, &str)]) -> Response,
    active: &impl Fn() -> bool,
) -> Response {
    let duration = s.seconds.to_string();
    let mut failed = false;
    for (t, a) in queries(s) {
        if !active() {
            return Err(());
        }
        let args = [("track_name", t.as_str()), ("artist_name", a.as_str())];
        match fetch(
            GET,
            &[
                args[0],
                args[1],
                ("album_name", &s.album),
                ("duration", &duration),
            ],
        ) {
            Ok(Some(x)) => {
                if let Some(c) = cached(&x) {
                    return Ok(Some(c));
                }
            }
            Err(_) => failed = true,
            _ => (),
        }
        if !active() {
            return Err(());
        }
        match fetch(SEARCH, &args) {
            Ok(Some(x)) => {
                let list = x.as_array().ok_or(())?;
                let delta = |v: &Value| {
                    (v["duration"].as_f64().unwrap_or_default() - s.seconds as f64).abs()
                };
                for (limit, key) in [
                    (LENGTH_MATCH, "syncedLyrics"),
                    (LENGTH_MATCH, "plainLyrics"),
                    (SYNC_MATCH, "syncedLyrics"),
                ] {
                    if let Some(value) = list
                        .iter()
                        .filter(|v| {
                            delta(v) <= limit
                                && v[key].as_str().is_some_and(|w| !w.trim().is_empty())
                        })
                        .find_map(cached)
                    {
                        return Ok(Some(value));
                    }
                }
            }
            Ok(None) => (),
            Err(_) => failed = true,
        }
    }
    if failed {
        Err(())
    } else {
        Ok(None)
    }
}
pub(super) fn load(s: &Song, online: bool, active: impl Fn() -> bool) -> Vec<Line> {
    load_with(s, online, cache_dir().as_deref(), &active, &http, &embedded)
}
fn load_with(
    s: &Song,
    online: bool,
    dir: Option<&Path>,
    active: &impl Fn() -> bool,
    fetch: &impl Fn(&str, &[(&str, &str)]) -> Response,
    local: &impl Fn(&Song) -> Option<Vec<Line>>,
) -> Vec<Line> {
    if !s.supported() || !active() {
        return vec![];
    }
    let path = dir.map(|d| d.join(filename(&s.key())));
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        - APPLE_EPOCH;
    if let Some(c) = path
        .as_ref()
        .and_then(|p| fs::read(p).ok())
        .and_then(|data| serde_json::from_slice::<Value>(&data).ok())
    {
        if let Some(l) = lines(&c) {
            return l;
        }
        if c["missingAt"]
            .as_f64()
            .is_some_and(|at| now - at < MISS_TTL.as_secs_f64())
        {
            return local(s).unwrap_or_default();
        }
    }
    if online {
        if let Ok(result) = lookup(s, fetch, active) {
            if !active() {
                return vec![];
            }
            let data = result.unwrap_or_else(|| json!({"missingAt":now}));
            if let Some(p) = path {
                write(&p, &data)
            }
            if let Some(l) = lines(&data) {
                return l;
            }
        }
    }
    if active() {
        local(s).unwrap_or_default()
    } else {
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    fn demo() -> Song {
        Song {
            title: "Track (feat. Friend) [Official Audio]".into(),
            artist: "Fixture - Topic".into(),
            album: "Record".into(),
            source: if cfg!(target_os = "macos") {
                "com.spotify.client"
            } else {
                "org.mpris.MediaPlayer2.spotify"
            }
            .into(),
            seconds: 100,
            #[cfg(target_os = "macos")]
            youtube_app: false,
        }
    }
    fn none(_: &Song) -> Option<Vec<Line>> {
        None
    }
    #[test]
    fn lrc_offsets_multiples_and_instrumental_lines() {
        let l = lrc("[00:20][00:01.5]First\n[offset:500]\n[00:03.00]\n[ar:fixture]");
        assert_eq!(
            l.iter().map(|l| l.at.unwrap()).collect::<Vec<_>>(),
            [1., 2.5, 19.5]
        );
        assert_eq!(l[1].words, "♪");
        assert_eq!(
            queries(&demo()).last().unwrap(),
            &("Track".to_string(), "Fixture".to_string())
        );
    }
    #[test]
    fn direct_search_prefers_timed_close_match_then_plain() {
        let s = demo();
        let fetch = |url: &str, args: &[(&str, &str)]| {
            assert_eq!(args[0].1, s.title);
            if url == GET {
                assert_eq!(args[3].1, "100");
                Ok(None)
            } else {
                Ok(Some(
                    json!([{"duration":106,"syncedLyrics":"[00:00]outside"},{"duration":101,"plainLyrics":"plain"},{"duration":103,"syncedLyrics":"[00:03]inside"}]),
                ))
            }
        };
        assert_eq!(
            lookup(&s, &fetch, &|| true).unwrap().unwrap()["synced"],
            "[00:03]inside"
        );
    }
    #[test]
    fn positive_and_negative_caches_and_offline_errors() {
        let dir = std::env::temp_dir().join(format!("notch-lyric-cache-{}", std::process::id()));
        let s = demo();
        let get = |_: &str, _: &[(&str, &str)]| Ok(Some(json!({"plainLyrics":"sample"})));
        assert_eq!(
            load_with(&s, true, Some(&dir), &|| true, &get, &none)[0].words,
            "sample"
        );
        let never = |_: &str, _: &[(&str, &str)]| -> Response {
            panic!("unexpected lyrics network request")
        };
        assert_eq!(
            load_with(&s, false, Some(&dir), &|| true, &never, &none)[0].words,
            "sample"
        );
        let mut missing = s.clone();
        missing.title = "unique missing".into();
        let count = Cell::new(0);
        let not_found = |_: &str, _: &[(&str, &str)]| {
            count.set(count.get() + 1);
            Ok(None)
        };
        load_with(&missing, true, Some(&dir), &|| true, &not_found, &none);
        assert!(count.get() > 0);
        load_with(&missing, true, Some(&dir), &|| true, &never, &none);
        let filepath = dir.join(filename(&missing.key()));
        write(&filepath, &json!({"missingAt":0}));
        load_with(&missing, true, Some(&dir), &|| true, &get, &none);
        assert!(lines(&serde_json::from_slice(&fs::read(filepath).unwrap()).unwrap()).is_some());
        let mut transient = s.clone();
        transient.title = "transient".into();
        load_with(
            &transient,
            true,
            Some(&dir),
            &|| true,
            &|_, _| Err(()),
            &none,
        );
        assert!(!dir.join(filename(&transient.key())).exists());
        assert_eq!(
            load_with(&transient, false, Some(&dir), &|| true, &never, &|_| Some(
                plain("local")
            ))[0]
                .words,
            "local"
        );
        assert!(load_with(&transient, true, Some(&dir), &|| false, &never, &none).is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
