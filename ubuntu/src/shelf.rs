use std::io::Write;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, io};

const USER_DIRECTORY_MODE: u32 = 0o700;
const USER_FILE_MODE: u32 = 0o600;
const RELATIVE_SHELF_PATH: &str = "notch/shelf";

pub(super) fn state_file(relative: &str) -> io::Result<PathBuf> {
    let state = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No user state directory"))?;
    Ok(state.join(relative))
}
pub(super) const DROP_FOLDER: &str = "notch/drops";

pub(super) fn save_drop(name: &str, extension: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let directory = state_file(DROP_FOLDER)?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(USER_DIRECTORY_MODE)
        .create(&directory)?;
    for number in 1.. {
        let path = directory.join(format!("{name}-{number}.{extension}"));
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(USER_FILE_MODE)
            .open(&path)
        {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            result => result?,
        };
        if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(error);
        }
        return Ok(path);
    }
    unreachable!()
}
const FORMAT: &[u8] = b"notch-shelf/2";
const SECONDS_PER_DAY: u64 = 86_400;
pub const EXPIRY_OPTIONS: [(u32, &str); 4] =
    [(0, "Never"), (1, "1 day"), (7, "7 days"), (30, "30 days")];
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    added: u64,
}
pub struct Shelf {
    file: PathBuf,
    pub entries: Vec<Entry>,
    pub expiry: u32,
}
impl Shelf {
    pub fn user() -> io::Result<Self> {
        Self::read(state_file(RELATIVE_SHELF_PATH)?)
    }
    fn read(file: PathBuf) -> io::Result<Self> {
        let bytes = match fs::read(&file) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid shelf metadata");
        let mut fields = bytes.split(|b| *b == 0);
        let modern = fields.next() == Some(FORMAT);
        let mut shelf = Self {
            file,
            entries: Vec::new(),
            expiry: 0,
        };
        if modern {
            let parse = |raw: Option<&[u8]>| {
                raw.and_then(|p| std::str::from_utf8(p).ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .ok_or_else(invalid)
            };
            let days = parse(fields.next())?;
            shelf.expiry = EXPIRY_OPTIONS
                .iter()
                .map(|&(days, _)| days)
                .find(|&d| d as u64 == days)
                .ok_or_else(invalid)?;
            while let Some(stamp) = fields.next() {
                if stamp.is_empty() {
                    if fields.next().is_some() {
                        return Err(invalid());
                    }
                    break;
                }
                let added = parse(Some(stamp))?;
                let path = PathBuf::from(std::ffi::OsString::from_vec(
                    fields.next().ok_or_else(invalid)?.to_vec(),
                ));
                if !path.is_absolute() {
                    return Err(invalid());
                }
                shelf.entries.push(Entry { path, added });
            }
        } else if !bytes.is_empty() {
            let added = now();
            let entries: Vec<Entry> = bytes
                .split(|b| *b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| PathBuf::from(std::ffi::OsString::from_vec(s.to_vec())))
                .filter(|p| p.is_absolute())
                .map(|path| Entry { path, added })
                .collect();
            if shelf.save(entries.clone(), 0).is_err() {
                shelf.entries = entries;
            }
        }
        Ok(shelf)
    }
    fn save(&mut self, entries: Vec<Entry>, expiry: u32) -> io::Result<()> {
        if self.entries == entries && self.expiry == expiry {
            return Ok(());
        }
        let dir = self.file.parent().unwrap();
        fs::DirBuilder::new()
            .recursive(true)
            .mode(USER_DIRECTORY_MODE)
            .create(dir)?;
        let generation = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp = self
            .file
            .with_extension(format!("tmp-{}-{generation}", std::process::id()));
        let mut writer = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(USER_FILE_MODE)
            .open(&tmp)?;
        let result = (|| {
            writer.write_all(FORMAT)?;
            write!(writer, "\0{expiry}\0")?;
            for entry in &entries {
                write!(writer, "{}\0", entry.added)?;
                writer.write_all(entry.path.as_os_str().as_bytes())?;
                writer.write_all(&[0])?;
            }
            writer.sync_all()?;
            fs::rename(&tmp, &self.file)
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(tmp);
            return Err(e);
        }
        self.entries = entries;
        self.expiry = expiry;
        Ok(())
    }
    pub fn add(&mut self, incoming: impl IntoIterator<Item = PathBuf>) -> io::Result<bool> {
        let mut entries = self.entries.clone();
        let added = now();
        let mut accepted = false;
        for p in incoming {
            if p.is_absolute() && p.exists() {
                accepted = true;
                if !entries.iter().any(|entry| entry.path == p) {
                    entries.push(Entry { path: p, added });
                }
            }
        }
        self.save(entries, self.expiry)?;
        Ok(accepted)
    }
    pub fn set_expiry(&mut self, days: u32, at: u64) -> io::Result<bool> {
        if !EXPIRY_OPTIONS.iter().any(|&(option, _)| option == days) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Unknown shelf expiry",
            ));
        }
        let max_age = u64::from(days) * SECONDS_PER_DAY;
        let retained = |entry: &Entry| days == 0 || at.saturating_sub(entry.added) <= max_age;
        if self.expiry == days && (days == 0 || self.entries.iter().all(retained)) {
            return Ok(false);
        }
        let entries: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| retained(entry))
            .cloned()
            .collect();
        let removed = entries.len() != self.entries.len();
        self.save(entries, days)?;
        Ok(removed)
    }
    pub fn next_expiry(&self, at: u64) -> Option<u32> {
        if self.expiry == 0 {
            return None;
        }
        self.entries
            .iter()
            .map(|entry| {
                entry
                    .added
                    .saturating_add(u64::from(self.expiry) * SECONDS_PER_DAY)
                    .saturating_add(1)
                    .saturating_sub(at)
                    .clamp(1, u32::MAX as u64) as u32
            })
            .min()
    }
    pub fn remove(&mut self, p: &Path) -> io::Result<()> {
        self.save(
            self.entries
                .iter()
                .filter(|item| item.path != p)
                .cloned()
                .collect(),
            self.expiry,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrates_legacy_names_and_persists_their_age_and_expiry() {
        let dir = env::temp_dir().join(format!("notch-expiry-legacy-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("shelf");
        let item = dir.join("Legacy.txt");
        fs::write(&item, b"original").unwrap();
        let mut old = item.as_os_str().as_bytes().to_vec();
        old.push(0);
        fs::write(&file, old).unwrap();
        let mut s = Shelf::read(file.clone()).unwrap();
        assert_eq!(s.expiry, 0);
        let added = s.entries[0].added;
        assert!(s.next_expiry(added).is_none());
        assert!(!s.set_expiry(7, added).unwrap());
        let mut s = Shelf::read(file.clone()).unwrap();
        assert_eq!(s.entries[0].added, added);
        assert_eq!(s.expiry, 7);
        let boundary = added + 7 * SECONDS_PER_DAY;
        assert_eq!(s.next_expiry(boundary), Some(1));
        assert!(!s.set_expiry(7, boundary).unwrap());
        assert!(s.set_expiry(7, boundary + 1).unwrap());
        assert!(s.next_expiry(boundary + 1).is_none());
        assert!(Shelf::read(file).unwrap().entries.is_empty());
        assert_eq!(fs::read(item).unwrap(), b"original");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn rejects_corrupt_versioned_entries_without_overwriting_state() {
        let path = env::temp_dir().join(format!("notch-expiry-invalid-{}", std::process::id()));
        let bytes = b"notch-shelf/2\x007\x00invalid\x00/path\x00";
        fs::write(&path, bytes).unwrap();
        assert!(Shelf::read(path.clone()).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn persists_non_utf8_names_and_removal_keeps_file() {
        let dir = env::temp_dir().join(format!("notch-shelf-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let item = dir.join(std::ffi::OsString::from_vec(b"file\n\xff".to_vec()));
        fs::write(&item, b"fixture").unwrap();
        let shelf = dir.join("state/shelf");
        let mut s = Shelf::read(shelf.clone()).unwrap();
        assert!(s
            .add([item.clone(), item.clone(), dir.join("missing")])
            .unwrap());
        let mut s = Shelf::read(shelf).unwrap();
        assert_eq!(s.entries.len(), 1);
        assert_eq!(s.entries[0].path, item);
        s.remove(&item).unwrap();
        assert!(s.entries.is_empty());
        assert!(item.is_file());
        fs::remove_dir_all(dir).unwrap();
    }
}
