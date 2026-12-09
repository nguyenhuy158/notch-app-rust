use super::request;
use cocoa::base::{id, nil, YES};
use cocoa::foundation::{NSAutoreleasePool, NSString};
use objc::{msg_send, sel, sel_impl};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

const DIRECTORY: &str = "Library/Application Support/dev.nguyenhuy158.roost-rust/push";
const ENDPOINT: &str = "push.sock";
const LOCK: &str = "owner.lock";
const OWNER_ONLY: u32 = 0o700;
const OTHER_ACCESS: u32 = 0o077;
const TIMEOUT: Duration = Duration::from_secs(2);
const MAX_PACKET: u64 = 32768;
const ACK: u8 = b'+';

fn directory() -> io::Result<PathBuf> {
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(DIRECTORY))
        .ok_or_else(|| io::Error::other("missing home directory"))
}
fn timeouts(stream: &UnixStream) -> io::Result<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))
}
pub(super) fn send(args: &[String]) -> Result<(), String> {
    request::parse(args)?;
    transmit(&serde_json::to_vec(args).map_err(|e| e.to_string())?)
}
pub(super) fn transmit(packet: &[u8]) -> Result<(), String> {
    if packet.len() as u64 > MAX_PACKET {
        return Err("push request is too large".into());
    }
    let transmit = || -> io::Result<()> {
        let mut stream = UnixStream::connect(directory()?.join(ENDPOINT))?;
        timeouts(&stream)?;
        stream.write_all(packet)?;
        stream.shutdown(Shutdown::Write)?;
        let mut reply = [0];
        stream.read_exact(&mut reply)?;
        if reply[0] != ACK {
            return Err(io::Error::other("invalid push reply"));
        }
        Ok(())
    };
    transmit().map_err(|e| format!("Could not deliver to Notch. Open Notch.app and retry ({e})."))
}
fn listen() -> io::Result<(UnixListener, std::fs::File)> {
    let dir = directory()?;
    DirBuilder::new()
        .recursive(true)
        .mode(OWNER_ONLY)
        .create(&dir)?;
    let meta = fs::symlink_metadata(&dir)?;
    if !meta.is_dir()
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.permissions().mode() & OTHER_ACCESS != 0
    {
        return Err(io::Error::other("push directory must be private"));
    }
    let file = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(dir.join(LOCK))?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let path = dir.join(ENDPOINT);
    match fs::symlink_metadata(&path) {
        Ok(old) if old.file_type().is_socket() => fs::remove_file(&path)?,
        Ok(_) => return Err(io::Error::other("push socket path occupied")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    Ok((UnixListener::bind(path)?, file))
}
fn receive(mut stream: UnixStream, target: usize) -> io::Result<()> {
    timeouts(&stream)?;
    let mut bytes = Vec::new();
    (&mut stream).take(MAX_PACKET + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PACKET {
        return Err(io::Error::other("oversized push request"));
    }
    if !super::valid(&bytes) {
        return Err(io::Error::other("invalid local command"));
    }
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let text =
            NSString::alloc(nil).init_str(std::str::from_utf8(&bytes).map_err(io::Error::other)?);
        let _: () = msg_send![target as id,performSelectorOnMainThread:sel!(receivePush:) withObject:text waitUntilDone:YES];
        let _: () = msg_send![text, release];
        let _: () = msg_send![pool, drain];
    }
    stream.write_all(&[ACK])
}
pub(super) fn start(target: usize) {
    std::thread::spawn(move || {
        let (listener, _lock) = match listen() {
            Ok(v) => v,
            Err(e) => {
                eprintln!("Notch push listener: {e}");
                return;
            }
        };
        for stream in listener.incoming() {
            match stream {
                Ok(s) => {
                    let _ = receive(s, target);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    });
}
