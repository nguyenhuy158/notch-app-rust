use crate::shelf::state_file;
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const FILE: &str = "notch/focus-v1";
pub const MINUTE: u64 = 60;
pub const PRESETS: [u64; 3] = [15, 25, 50];
pub const BREAK: u64 = 5;
const DIRECTORY_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Focus,
    Break,
}
impl Phase {
    pub fn title(self) -> &'static str {
        match self {
            Self::Focus => "Focus",
            Self::Break => "Break",
        }
    }
    pub fn completed(self) -> &'static str {
        match self {
            Self::Focus => "Focus session complete",
            Self::Break => "Break complete",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Session {
    Running(Phase, u64),
    Paused(Phase, u64),
}
impl Session {
    pub fn phase(self) -> Phase {
        match self {
            Self::Running(p, _) | Self::Paused(p, _) => p,
        }
    }
    pub fn remaining(self, now: u64) -> u64 {
        match self {
            Self::Running(_, end) => end.saturating_sub(now),
            Self::Paused(_, left) => left,
        }
    }
    pub fn paused(self) -> bool {
        matches!(self, Self::Paused(..))
    }
    fn encode(self) -> String {
        let (kind, seconds) = match self {
            Self::Running(_, s) => ("running", s),
            Self::Paused(_, s) => ("paused", s),
        };
        format!("{} {kind} {seconds}\n", self.phase().title())
    }
    fn decode(text: &str) -> Option<Self> {
        let mut fields = text.split_whitespace();
        let phase = match fields.next()? {
            "Focus" => Phase::Focus,
            "Break" => Phase::Break,
            _ => return None,
        };
        let kind = fields.next()?;
        let seconds = fields.next()?.parse().ok()?;
        if fields.next().is_some() {
            return None;
        }
        match kind {
            "running" => Some(Self::Running(phase, seconds)),
            "paused" if seconds > 0 => Some(Self::Paused(phase, seconds)),
            _ => None,
        }
    }
}
pub enum Action {
    Start(Phase, u64),
    Toggle,
    Cancel,
}
pub fn change(session: Option<Session>, action: Action, now: u64) -> Option<Session> {
    match (session, action) {
        (None, Action::Start(p, minutes)) => Some(Session::Running(p, now + minutes * MINUTE)),
        (Some(Session::Running(p, end)), Action::Toggle) if end > now => {
            Some(Session::Paused(p, end - now))
        }
        (Some(Session::Paused(p, left)), Action::Toggle) => {
            Some(Session::Running(p, now.saturating_add(left)))
        }
        (_, Action::Cancel) => None,
        _ => session,
    }
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn path() -> io::Result<PathBuf> {
    state_file(FILE)
}
pub fn load(path: &Path) -> io::Result<Option<Session>> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(Session::decode(&s)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
pub fn save(path: &Path, session: Option<Session>) -> io::Result<()> {
    let Some(s) = session else {
        return match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        };
    };
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid state path"))?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(DIRECTORY_MODE)
        .create(parent)?;
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = path.with_extension(format!("{}-{unique}", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(FILE_MODE)
        .open(&tmp)?;
    let result = file
        .write_all(s.encode().as_bytes())
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persisted_session_resumes_with_its_paused_duration() {
        let dir = std::env::temp_dir().join(format!("notch-focus-{}", std::process::id()));
        let path = dir.join("test");
        let running = change(None, Action::Start(Phase::Focus, 25), 100);
        assert_eq!(running, Some(Session::Running(Phase::Focus, 1600)));
        let paused = change(running, Action::Toggle, 281);
        save(&path, paused).unwrap();
        let restored = load(&path).unwrap();
        assert_eq!(restored.unwrap().remaining(8000), 1319);
        let resumed = change(restored, Action::Toggle, 8000);
        assert_eq!(resumed, Some(Session::Running(Phase::Focus, 9319)));
        assert_eq!(resumed.unwrap().remaining(9320), 0);
        save(&path, change(resumed, Action::Cancel, 8000)).unwrap();
        assert_eq!(load(&path).unwrap(), None);
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn break_survives_restart_and_rejects_overlapping_start() {
        let session = change(None, Action::Start(Phase::Break, 5), 10).unwrap();
        assert_eq!(Session::decode(&session.encode()), Some(session));
        assert_eq!(
            change(Some(session), Action::Start(Phase::Focus, 25), 15),
            Some(session)
        );
        assert_eq!(session.remaining(1000), 0);
        assert_eq!(Session::decode("Break paused 0"), None);
        assert_eq!(Session::decode("unknown running 9"), None);
    }
}
