use serde_json::{json, Value};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const WINDOWS: [&str; 2] = ["five_hour", "seven_day"];
const LOCK_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(800);
const LOCK_RETRY: std::time::Duration = std::time::Duration::from_millis(10);
const ACCOUNT_REFRESH_SECONDS: f64 = 60.;
const SNAPSHOT: &str = "limits.json";
const NEXT: &str = "limits.next";
const LOCK: &str = "writer.lock";
const FULL: f64 = 100.;
const PRIVATE: u32 = 0o600;
const ACCOUNT_FILES: [&str; 2] = [".claude.json", ".claude/.claude.json"];
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Limit {
    pub(super) used: f64,
    pub(super) reset: f64,
}
impl Limit {
    fn parse(v: &Value) -> Option<Self> {
        Some(Self {
            used: v.get("used_percentage")?.as_f64()?.clamp(0., FULL),
            reset: v.get("resets_at")?.as_f64()?,
        })
    }
    fn encode(self) -> Value {
        json!({"used_percentage":self.used,"resets_at":self.reset})
    }
    pub(super) fn current(self, now: f64) -> f64 {
        if self.reset <= now {
            0.
        } else {
            self.used
        }
    }
}
#[derive(Clone, Default, PartialEq, Debug)]
pub(super) struct Usage {
    pub(super) limits: [Option<Limit>; 2],
    account: Option<String>,
    account_check: f64,
    pub(super) updated: f64,
}
fn parse_limits(v: &Value) -> [Option<Limit>; 2] {
    WINDOWS.map(|name| v.get(name).and_then(Limit::parse))
}
fn account(home: &Path) -> Option<String> {
    ACCOUNT_FILES.iter().find_map(|name| {
        let data = File::open(home.join(name)).ok()?;
        let obj: Value = serde_json::from_reader(data).ok()?;
        obj.pointer("/oauthAccount/accountUuid")?
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    })
}
fn folder(home: &Path) -> PathBuf {
    home.join("Library/Application Support/Roost Rust/Claude Usage")
}
pub(super) fn read(home: &Path) -> Usage {
    let load = || -> Option<Usage> {
        let obj: Value =
            serde_json::from_reader(File::open(folder(home).join(SNAPSHOT)).ok()?).ok()?;
        Some(Usage {
            limits: parse_limits(&obj),
            account: obj
                .get("account")
                .and_then(Value::as_str)
                .map(str::to_owned),
            account_check: obj
                .get("account_checked")
                .and_then(Value::as_f64)
                .unwrap_or_default(),
            updated: obj
                .get("updated")
                .and_then(Value::as_f64)
                .unwrap_or_default(),
        })
    };
    load().unwrap_or_default()
}
pub(super) fn line(payload: &Value) -> String {
    let limits = &payload["rate_limits"];
    WINDOWS
        .iter()
        .zip(["5h", "7d"])
        .filter_map(|(key, label)| {
            let p = limits.get(key)?.get("used_percentage")?.as_f64()?;
            Some(format!("{label} {:.0}%", p.round()))
        })
        .collect::<Vec<_>>()
        .join("  ")
}
pub(super) fn ingest(home: &Path, payload: &Value, now: f64) -> io::Result<bool> {
    let incoming = parse_limits(&payload["rate_limits"]);
    if incoming.iter().all(Option::is_none) {
        return Ok(false);
    }
    let dir = folder(home);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    let private = |name: &str| {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(PRIVATE)
            .custom_flags(libc::O_NOFOLLOW)
            .open(dir.join(name))
    };
    let guard = private(LOCK)?;
    let deadline = std::time::Instant::now() + LOCK_TIMEOUT;
    while unsafe { libc::flock(guard.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::WouldBlock || std::time::Instant::now() >= deadline {
            return Err(error);
        }
        std::thread::sleep(LOCK_RETRY);
    }
    let mut old = read(home);
    let previous = old.clone();
    if now - old.account_check >= ACCOUNT_REFRESH_SECONDS || now < old.account_check {
        if let Some(id) = account(home) {
            if old.account.is_some() && old.account.as_ref() != Some(&id) {
                old.limits = [None, None];
            }
            old.account = Some(id);
        }
        old.account_check = now;
    }
    for (slot, new) in old.limits.iter_mut().zip(incoming) {
        if new.is_some() {
            *slot = new;
        }
    }
    if old.limits == previous.limits
        && old.account == previous.account
        && old.account_check == previous.account_check
    {
        return Ok(false);
    }
    let changed = old.limits != previous.limits || old.account != previous.account;
    if changed {
        old.updated = now;
    }
    let encoded = json!({"five_hour":old.limits[0].map(Limit::encode),"seven_day":old.limits[1].map(Limit::encode),"account":old.account,"account_checked":old.account_check,"updated":old.updated});
    let mut file = private(NEXT)?;
    file.set_len(0)?;
    file.write_all(encoded.to_string().as_bytes())?;
    file.sync_all()?;
    fs::rename(dir.join(NEXT), dir.join(SNAPSHOT))?;
    Ok(changed)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merge_partial_limit_updates_and_reset_when_account_changes() {
        let home = std::env::temp_dir().join(format!("roost-usage-test-{}", std::process::id()));
        fs::create_dir(&home).unwrap();
        let account = |id: &str| {
            fs::write(
                home.join(ACCOUNT_FILES[0]),
                json!({"oauthAccount":{"accountUuid":id}}).to_string(),
            )
            .unwrap()
        };
        let payload = |key: &str, p: f64| json!({"rate_limits":{key:{"used_percentage":p,"resets_at":10000}}});
        account("fixture-A");
        let five = payload("five_hour", 120.);
        assert_eq!(line(&five), "5h 120%");
        assert!(ingest(&home, &five, 100.).unwrap());
        assert!(ingest(&home, &payload("seven_day", 16.), 101.).unwrap());
        assert!(!ingest(&home, &five, 102.).unwrap());
        assert_eq!(read(&home).limits[0].unwrap().used, 100.);
        account("fixture-B");
        assert!(ingest(&home, &payload("seven_day", 30.), 170.).unwrap());
        let s = read(&home);
        assert_eq!(s.limits[0], None);
        assert_eq!(s.limits[1].unwrap().current(10000.), 0.);
        fs::remove_dir_all(home).unwrap();
    }
}
