use serde_json::Value;
use std::{
    ffi::CString,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

const DAYS: usize = 2;
const FILES: usize = 4;
const TAIL: u64 = 512 * 1024;
const SHORT_MINUTES: i64 = 300;
const LONG_MINUTES: i64 = 10080;
const DAY_MINUTES: i64 = 1440;
const HOUR: i64 = 3600;
const MINUTE: i64 = 60;
const DATE_LEN: usize = 19;
const MARKER: &[u8] = br#""rate_limits""#;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub used: f64,
    pub reset: f64,
}
impl Limit {
    pub fn current(self, now: f64) -> f64 {
        if self.reset <= now {
            0.
        } else {
            self.used
        }
    }
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Snapshot {
    pub five_hour: Option<Limit>,
    pub weekly: Option<Limit>,
    pub plan: Option<String>,
    pub updated: Option<f64>,
}

pub fn date(timestamp: &str) -> Option<f64> {
    let (civil, tail) = (timestamp.get(..DATE_LEN)?, timestamp.get(DATE_LEN..)?);
    let (frac, offset) = if let Some(frac) = tail.strip_suffix('Z') {
        (frac, 0)
    } else {
        let cut = tail.len().checked_sub(6)?;
        let (frac, zone) = (tail.get(..cut)?, tail.get(cut..)?);
        let zone = zone.as_bytes();
        if !matches!(zone[0], b'+' | b'-') || zone[3] != b':' {
            return None;
        }
        let pair = |bytes: &[u8]| {
            bytes
                .iter()
                .all(u8::is_ascii_digit)
                .then(|| i64::from(bytes[0] - b'0') * 10 + i64::from(bytes[1] - b'0'))
        };
        let hours = pair(&zone[1..3])?;
        let minutes = pair(&zone[4..6])?;
        if hours >= 24 || minutes >= 60 {
            return None;
        }
        (
            frac,
            (hours * HOUR + minutes * MINUTE) * if zone[0] == b'+' { 1 } else { -1 },
        )
    };
    let fraction = if frac.is_empty() {
        0.
    } else {
        let digits = frac.strip_prefix('.')?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        frac.parse::<f64>().ok()?
    };
    let format = CString::new("%Y-%m-%dT%H:%M:%S").ok()?;
    let value = CString::new(civil).ok()?;
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let end = libc::strptime(value.as_ptr(), format.as_ptr(), &mut tm);
        if end.is_null() || *end != 0 {
            return None;
        }
        Some((libc::timegm(&mut tm) as i64 - offset) as f64 + fraction)
    }
}
fn record(line: &[u8], now: f64) -> Option<Snapshot> {
    if !line.windows(MARKER.len()).any(|v| v == MARKER) {
        return None;
    }
    let v: Value = serde_json::from_slice(line).ok()?;
    let payload = v.get("payload").unwrap_or(&v);
    if payload
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|s| s != "token_count")
    {
        return None;
    }
    let limits = payload.get("rate_limits")?.as_object()?;
    let updated = v.get("timestamp").and_then(Value::as_str).and_then(date);
    let mut snapshot = Snapshot {
        updated,
        plan: limits
            .get("plan_type")
            .and_then(Value::as_str)
            .map(str::to_owned),
        ..Default::default()
    };
    for (key, default) in [("primary", SHORT_MINUTES), ("secondary", LONG_MINUTES)] {
        let Some(window) = limits.get(key) else {
            continue;
        };
        let Some(used) = window.get("used_percent").and_then(Value::as_f64) else {
            continue;
        };
        let Some(reset) = window.get("resets_at").and_then(Value::as_f64).or_else(|| {
            window
                .get("resets_in_seconds")?
                .as_f64()
                .map(|s| updated.unwrap_or(now) + s)
        }) else {
            continue;
        };
        let limit = Some(Limit {
            used: used.clamp(0., 100.),
            reset,
        });
        let minutes = window
            .get("window_minutes")
            .and_then(Value::as_i64)
            .unwrap_or(default);
        if minutes <= DAY_MINUTES {
            snapshot.five_hour = limit
        } else {
            snapshot.weekly = limit
        }
    }
    (snapshot.five_hour.is_some() || snapshot.weekly.is_some()).then_some(snapshot)
}
fn from_file(path: &Path, now: f64) -> Option<Snapshot> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let start = size.saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut data = Vec::new();
    file.take(TAIL).read_to_end(&mut data).ok()?;
    let data = if start > 0 {
        data.splitn(2, |b| *b == b'\n').nth(1)?
    } else {
        &data
    };
    data.rsplit(|b| *b == b'\n')
        .find_map(|line| record(line, now))
}
fn dirs(path: &Path, digits: usize) -> Vec<PathBuf> {
    let mut out: Vec<_> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| {
            let name = e.file_name();
            let n = name.as_encoded_bytes();
            n.len() == digits && n.iter().all(u8::is_ascii_digit)
        })
        .map(|e| e.path())
        .collect();
    out.sort_unstable_by(|a, b| b.cmp(a));
    out
}
pub fn recent_days(sessions: &Path) -> Vec<PathBuf> {
    dirs(sessions, 4)
        .into_iter()
        .flat_map(|y| dirs(&y, 2))
        .flat_map(|m| dirs(&m, 2))
        .take(DAYS)
        .collect()
}
pub fn latest(sessions: &Path, now: f64) -> Option<Snapshot> {
    let mut files = Vec::new();
    for d in recent_days(sessions) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let path = e.path();
            if path.extension().is_some_and(|x| x == "jsonl")
                && e.file_type().is_ok_and(|t| t.is_file())
            {
                let modified = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                files.push((modified, path));
            }
        }
    }
    files.sort_unstable_by(|a, b| b.cmp(a));
    files
        .into_iter()
        .take(FILES)
        .find_map(|(_, p)| from_file(&p, now))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits_scan_to_recent_days_and_complete_lines_in_the_tail() {
        use std::io::Write;
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!(
            "notch-codex-bounds-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let old = root.join("2026/11/30");
        let yesterday = root.join("2026/12/01");
        let today = root.join("2026/12/02");
        for day in [&old, &yesterday, &today] {
            fs::create_dir_all(day).unwrap();
        }
        let entry=br#"{"payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":31,"resets_in_seconds":15}}}}"#;
        fs::write(old.join("rollout-old.jsonl"), entry).unwrap();
        symlink(old.join("rollout-old.jsonl"), today.join("linked.jsonl")).unwrap();
        let rollout = today.join("rollout-synthetic.jsonl");
        let mut file = File::create(&rollout).unwrap();
        file.write_all(entry).unwrap();
        file.write_all(&vec![b' '; TAIL as usize]).unwrap();
        file.write_all(b"\n").unwrap();
        assert!(latest(&root, 100.).is_none());
        file.write_all(entry).unwrap();
        file.write_all(b"\n{incomplete").unwrap();
        file.sync_all().unwrap();
        assert_eq!(
            latest(&root, 100.).unwrap().five_hour,
            Some(Limit {
                used: 31.,
                reset: 115.
            })
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn normalizes_windows_and_relative_resets_without_reading_messages() {
        let input=br#"{"timestamp":"1970-01-02T02:00:00.500+02:00","payload":{"type":"token_count","rate_limits":{"plan_type":"plus","primary":{"window_minutes":10080,"used_percent":190,"resets_in_seconds":60},"secondary":{"window_minutes":300,"used_percent":12,"resets_at":40}}}}"#;
        let s = record(input, 0.).unwrap();
        assert_eq!(s.updated, Some(86400.5));
        assert_eq!(
            s.weekly,
            Some(Limit {
                used: 100.,
                reset: 86460.5
            })
        );
        assert_eq!(s.five_hour.unwrap().current(40.), 0.);
        assert!(record(br#"{"payload":{"type":"message","rate_limits":{"primary":{"used_percent":12,"resets_at":40}}}}"#,0.).is_none());
    }
}
