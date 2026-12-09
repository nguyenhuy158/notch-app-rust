use super::model::{self, Offline};
use crate::shelf::state_file;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::Duration,
};

const ROOT: &str = "notch/chirp";
const CONFIG: &str = "account.json";
const TOOL: &str = "/usr/bin/secret-tool";
const ATTR: &str = "notch-chirp-account";
const LABEL: &str = "Notch · Chirp";
const SYNC_PERIOD: Duration = Duration::from_secs(30 * 60);
const PRIVATE_FILE: u32 = 0o600;
const PRIVATE_DIR: u32 = 0o700;
const ID_BYTES: usize = 16;
const READ_ERROR: &str = "Could not read saved cards.";
const WRITE_ERROR: &str = "Could not save Chirp data.";
const KEY_ERROR: &str = "Could not access the desktop keyring.";
const CREDENTIAL_ERROR: &str = "The saved Chirp token is unavailable.";

#[derive(Clone, Serialize, Deserialize)]
struct Account {
    id: String,
    base: String,
}
impl Account {
    fn cache(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.json", self.id))
    }
    fn valid(&self) -> bool {
        self.id.len() == ID_BYTES * 2
            && self.id.bytes().all(|b| b.is_ascii_hexdigit())
            && model::endpoint(&self.base, "").is_ok()
    }
}
#[derive(Clone, Default)]
pub(super) struct View {
    pub base: Option<String>,
    pub synced: Option<u64>,
    pub offline: Offline,
    pub message: String,
}
pub(super) enum Action {
    Connect(String, String),
    Disconnect,
    Sync,
    Answer(i64, bool, String, u32),
}
pub(super) type Worker = Sender<Action>;

fn key(action: &str, id: &str, value: Option<&str>) -> Result<Option<String>, String> {
    let mut c = Command::new(TOOL);
    c.arg(action);
    if value.is_some() {
        c.args(["--label", LABEL]);
    }
    c.args([ATTR, id])
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    c.stdin(if value.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    let mut child = c.spawn().map_err(|_| KEY_ERROR)?;
    if let Some(v) = value {
        if let Err(e) = child.stdin.take().ok_or(KEY_ERROR)?.write_all(v.as_bytes()) {
            let _ = child.wait();
            return Err(e.to_string());
        }
    }
    let output = child.wait_with_output().map_err(|_| KEY_ERROR)?;
    if !output.status.success() {
        return Err(if action == "lookup" {
            CREDENTIAL_ERROR
        } else {
            KEY_ERROR
        }
        .into());
    }
    Ok((action == "lookup").then(|| {
        String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_owned()
    }))
}
struct Session {
    dir: PathBuf,
    account: Option<Account>,
    synced: Option<u64>,
    state: Offline,
    error: String,
}
impl Session {
    fn open() -> Result<Self, String> {
        let dir = state_file(ROOT).map_err(|_| READ_ERROR)?;
        let config = dir.join(CONFIG);
        let account = match fs::read(config) {
            Ok(data) => {
                let a: Account = serde_json::from_slice(&data).map_err(|_| READ_ERROR)?;
                if !a.valid() {
                    return Err(READ_ERROR.into());
                }
                Some(a)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(_) => return Err(READ_ERROR.into()),
        };
        let state = match &account {
            Some(a) => model::load(&a.cache(&dir)).map_err(|_| READ_ERROR)?,
            None => Offline::default(),
        };
        Ok(Self {
            dir,
            account,
            synced: None,
            state,
            error: String::new(),
        })
    }
    fn emit(&self) {
        super::deliver(View {
            base: self.account.as_ref().map(|a| a.base.clone()),
            synced: self.synced,
            offline: self.state.clone(),
            message: self.error.clone(),
        })
    }
    fn connect(&mut self, base: String, token: String) -> Result<(), String> {
        if self.account.is_some() {
            return Err("Disconnect the current account first.".into());
        }
        let base = model::endpoint(&base, "")?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(PRIVATE_DIR)
            .create(&self.dir)
            .map_err(|_| WRITE_ERROR)?;
        let mut bytes = [0; ID_BYTES];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| WRITE_ERROR)?;
        let id = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let a = Account { id, base };
        let cache = a.cache(&self.dir);
        let mut next = Offline::default();
        model::synchronize(&a.base, &token, &mut next, |_| Ok(()))?;
        next.save(&cache).map_err(|_| WRITE_ERROR)?;
        if let Err(e) = key("store", &a.id, Some(&token)) {
            let _ = fs::remove_file(cache);
            return Err(e);
        }
        let temp = self.dir.join(format!(".{}.tmp", a.id));
        let written = (|| -> io::Result<()> {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(PRIVATE_FILE)
                .open(&temp)?;
            serde_json::to_writer(&mut f, &a)?;
            f.sync_all()?;
            fs::rename(&temp, self.dir.join(CONFIG))
        })();
        if written.is_err() {
            let _ = key("clear", &a.id, None);
            let _ = fs::remove_file(cache);
            let _ = fs::remove_file(temp);
            return Err(WRITE_ERROR.into());
        }
        self.account = Some(a);
        self.state = next;
        self.synced = Some(crate::shelf::now());
        Ok(())
    }
    fn sync(&mut self) -> Result<(), String> {
        let Some(a) = &self.account else {
            return Ok(());
        };
        let token = key("lookup", &a.id, None)?.ok_or(CREDENTIAL_ERROR)?;
        let path = a.cache(&self.dir);
        model::synchronize(&a.base, &token, &mut self.state, |s| s.save(&path))?;
        self.synced = Some(crate::shelf::now());
        Ok(())
    }
    fn apply(&mut self, action: Action) -> Result<(), String> {
        match action {
            Action::Connect(base, token) => self.connect(base, token),
            Action::Sync => self.sync(),
            Action::Disconnect => {
                let Some(a) = &self.account else {
                    return Ok(());
                };
                key("clear", &a.id, None)?;
                fs::remove_file(self.dir.join(CONFIG)).map_err(|_| WRITE_ERROR)?;
                let cache = a.cache(&self.dir);
                self.account = None;
                self.synced = None;
                self.state = Offline::default();
                match fs::remove_file(cache) {
                    Ok(()) => Ok(()),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                    Err(_) => Err(WRITE_ERROR.into()),
                }
            }
            Action::Answer(id, remembered, date, seconds) => {
                let Some(a) = &self.account else {
                    return Ok(());
                };
                let mut next = self.state.clone();
                if next.answer(id, remembered, date, Some(seconds)) {
                    next.save(&a.cache(&self.dir)).map_err(|_| WRITE_ERROR)?;
                    self.state = next;
                    self.error.clear();
                    self.emit();
                    self.sync()?
                }
                Ok(())
            }
        }
    }
}
fn run(rx: Receiver<Action>) {
    let mut s = match Session::open() {
        Ok(s) => s,
        Err(e) => {
            super::deliver(View {
                message: e,
                ..Default::default()
            });
            return;
        }
    };
    s.emit();
    if s.account.is_some() {
        s.error = s.sync().err().unwrap_or_default();
        s.emit();
    }
    loop {
        let cmd = if s.account.is_some() {
            match rx.recv_timeout(SYNC_PERIOD) {
                Ok(a) => a,
                Err(RecvTimeoutError::Timeout) => Action::Sync,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(a) => a,
                Err(_) => return,
            }
        };
        s.error = s.apply(cmd).err().unwrap_or_default();
        s.emit();
    }
}
pub(super) fn start() -> Worker {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || run(rx));
    tx
}
