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
pub struct Shelf {
    file: PathBuf,
    pub paths: Vec<PathBuf>,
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
        let paths = bytes
            .split(|b| *b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| PathBuf::from(std::ffi::OsString::from_vec(s.to_vec())))
            .filter(|p| p.is_absolute())
            .collect();
        Ok(Self { file, paths })
    }
    fn save(&mut self, paths: Vec<PathBuf>) -> io::Result<()> {
        if self.paths == paths {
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
            for path in &paths {
                writer.write_all(path.as_os_str().as_bytes())?;
                writer.write_all(&[0])?;
            }
            writer.sync_all()?;
            fs::rename(&tmp, &self.file)
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(tmp);
            return Err(e);
        }
        self.paths = paths;
        Ok(())
    }
    pub fn add(&mut self, incoming: impl IntoIterator<Item = PathBuf>) -> io::Result<bool> {
        let mut paths = self.paths.clone();
        let mut accepted = false;
        for p in incoming {
            if p.is_absolute() && p.exists() {
                accepted = true;
                if !paths.contains(&p) {
                    paths.push(p);
                }
            }
        }
        self.save(paths)?;
        Ok(accepted)
    }
    pub fn remove(&mut self, p: &Path) -> io::Result<()> {
        self.save(
            self.paths
                .iter()
                .filter(|item| item.as_path() != p)
                .cloned()
                .collect(),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(s.paths.as_slice(), std::slice::from_ref(&item));
        s.remove(&item).unwrap();
        assert!(s.paths.is_empty());
        assert!(item.is_file());
        fs::remove_dir_all(dir).unwrap();
    }
}
