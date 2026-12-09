use block::{Block, ConcreteBlock};
use std::{
    ffi::{c_char, c_void, CString},
    fs::File,
    io::Read,
    path::Path,
    ptr::{null, null_mut},
    sync::mpsc,
    time::Duration,
};
type Obj = *mut c_void;
type Config = Block<(Obj,), ()>;
type Ready = Block<(i32, Obj), ()>;
type Sent = Block<(Obj,), ()>;
type Received = Block<(Obj, Obj, bool, Obj), ()>;
const TLS12: u16 = 0x0303;
const PSK_GCM: u16 = 0x00a8;
const READY: i32 = 3;
const FAILED: i32 = 4;
const CANCELLED: i32 = 5;
const CHUNK: usize = 256 * 1024;
const RESPONSE_LIMIT: usize = 4096;
const TIMEOUT: Duration = Duration::from_secs(25);
const PHONE_TYPE: &[u8] = b"_roost-iphone._tcp\0";
const APP_OS_QUEUE: i64 = 0;
#[link(name = "Network", kind = "framework")]
#[allow(improper_ctypes)]
extern "C" {
    static _nw_parameters_configure_protocol_default_configuration: *const Config;
    static _nw_content_context_default_message: Obj;
    fn nw_parameters_create_secure_tcp(tls: *const Config, tcp: *const Config) -> Obj;
    fn nw_parameters_set_include_peer_to_peer(p: Obj, on: bool);
    fn nw_endpoint_create_bonjour_service(
        name: *const c_char,
        kind: *const c_char,
        domain: *const c_char,
    ) -> Obj;
    fn nw_connection_create(ep: Obj, p: Obj) -> Obj;
    fn nw_connection_set_queue(c: Obj, q: Obj);
    fn nw_connection_set_state_changed_handler(c: Obj, b: &Ready);
    fn nw_connection_start(c: Obj);
    fn nw_connection_cancel(c: Obj);
    fn nw_connection_send(c: Obj, data: Obj, context: Obj, complete: bool, done: &Sent);
    fn nw_connection_receive(c: Obj, min: u32, max: u32, done: &Received);
    fn nw_protocol_copy_tls_definition() -> Obj;
    fn nw_connection_copy_protocol_metadata(c: Obj, definition: Obj) -> Obj;
    fn nw_tls_copy_sec_protocol_metadata(m: Obj) -> Obj;
    fn nw_tls_copy_sec_protocol_options(o: Obj) -> Obj;
    fn nw_release(o: Obj);
}
#[link(name = "Security", kind = "framework")]
extern "C" {
    fn sec_protocol_metadata_get_negotiated_tls_ciphersuite(m: Obj) -> u16;
    fn sec_protocol_options_add_pre_shared_key(o: Obj, key: Obj, id: Obj);
    fn sec_protocol_options_set_min_tls_protocol_version(o: Obj, v: u16);
    fn sec_protocol_options_set_max_tls_protocol_version(o: Obj, v: u16);
    fn sec_protocol_options_append_tls_ciphersuite(o: Obj, cipher: u16);
}
extern "C" {
    fn dispatch_get_global_queue(id: i64, flags: usize) -> Obj;
    fn dispatch_data_create(bytes: *const u8, n: usize, queue: Obj, destructor: Obj) -> Obj;
    fn dispatch_data_create_map(data: Obj, buffer: *mut *const u8, len: *mut usize) -> Obj;
    fn dispatch_release(data: Obj);
    fn os_release(value: Obj);
}
fn encoded(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
pub(super) fn header(name: &str, sender: &str, mime: &str, size: u64) -> Vec<u8> {
    format!("POST /receive HTTP/1.1\r\nHost: iphone\r\nConnection: close\r\nContent-Length: {size}\r\nContent-Type: {mime}\r\nX-Roost-Name: {}\r\nX-Roost-From: {}\r\n\r\n",encoded(name),encoded(sender)).into_bytes()
}
unsafe fn bytes(d: &[u8]) -> Obj {
    dispatch_data_create(d.as_ptr(), d.len(), null_mut(), null_mut())
}
struct Connection(Obj);
impl Drop for Connection {
    fn drop(&mut self) {
        unsafe {
            nw_connection_cancel(self.0);
            nw_release(self.0);
        }
    }
}
unsafe fn connect(ep: Obj, id: &str, key: &str) -> Result<Connection, String> {
    if ep.is_null() {
        return Err("The phone service is unavailable.".into());
    }
    let secret = key.as_bytes().to_owned();
    let identity = id.as_bytes().to_owned();
    let config = ConcreteBlock::new(move |opts: Obj| {
        let sec = nw_tls_copy_sec_protocol_options(opts);
        let k = bytes(&secret);
        let ident = bytes(&identity);
        sec_protocol_options_add_pre_shared_key(sec, k, ident);
        sec_protocol_options_set_min_tls_protocol_version(sec, TLS12);
        sec_protocol_options_set_max_tls_protocol_version(sec, TLS12);
        sec_protocol_options_append_tls_ciphersuite(sec, PSK_GCM);
        dispatch_release(k);
        dispatch_release(ident);
        os_release(sec);
    })
    .copy();
    let params = nw_parameters_create_secure_tcp(
        &*config,
        _nw_parameters_configure_protocol_default_configuration,
    );
    nw_parameters_set_include_peer_to_peer(params, true);
    let raw = nw_connection_create(ep, params);
    nw_release(ep);
    nw_release(params);
    if raw.is_null() {
        return Err("Could not create the connection.".into());
    }
    let conn = Connection(raw);
    let (tx, rx) = mpsc::channel();
    let state = ConcreteBlock::new(move |s: i32, _err: Obj| {
        if matches!(s, READY | FAILED | CANCELLED) {
            let _ = tx.send(s);
        }
    })
    .copy();
    nw_connection_set_queue(raw, dispatch_get_global_queue(APP_OS_QUEUE, 0));
    nw_connection_set_state_changed_handler(raw, &state);
    nw_connection_start(raw);
    match rx.recv_timeout(TIMEOUT) {
        Ok(READY) if authenticated(conn.0) => Ok(conn),
        _ => Err("Could not establish a secure connection with the paired phone.".into()),
    }
}
unsafe fn authenticated(conn: Obj) -> bool {
    let protocol = nw_protocol_copy_tls_definition();
    let m = nw_connection_copy_protocol_metadata(conn, protocol);
    nw_release(protocol);
    if m.is_null() {
        return false;
    }
    let sec = nw_tls_copy_sec_protocol_metadata(m);
    nw_release(m);
    if sec.is_null() {
        return false;
    }
    let cipher = sec_protocol_metadata_get_negotiated_tls_ciphersuite(sec);
    os_release(sec);
    cipher == PSK_GCM
}
unsafe fn send(c: &Connection, buf: &[u8]) -> Result<(), String> {
    let d = bytes(buf);
    let (tx, rx) = mpsc::channel();
    let done = ConcreteBlock::new(move |err: Obj| {
        let _ = tx.send(err.is_null());
    })
    .copy();
    nw_connection_send(c.0, d, _nw_content_context_default_message, true, &done);
    dispatch_release(d);
    if rx.recv_timeout(TIMEOUT) == Ok(true) {
        Ok(())
    } else {
        Err("The file transfer was interrupted.".into())
    }
}
unsafe fn acknowledge(c: &Connection) -> Result<(), String> {
    let mut response = Vec::new();
    while response.len() < RESPONSE_LIMIT {
        let (tx, rx) = mpsc::channel();
        let done = ConcreteBlock::new(move |data: Obj, _context: Obj, complete: bool, err: Obj| {
            let mut out = Vec::new();
            if !data.is_null() {
                let mut ptr = null();
                let mut n = 0;
                let map = dispatch_data_create_map(data, &mut ptr, &mut n);
                if n > 0 && !ptr.is_null() {
                    out.extend_from_slice(std::slice::from_raw_parts(ptr, n));
                }
                if !map.is_null() {
                    dispatch_release(map);
                }
            }
            let _ = tx.send((out, complete, !err.is_null()));
        })
        .copy();
        nw_connection_receive(c.0, 1, (RESPONSE_LIMIT - response.len()) as u32, &done);
        let (chunk, complete, error) = rx
            .recv_timeout(TIMEOUT)
            .map_err(|_| "No confirmation from the phone.")?;
        response.extend(chunk);
        if let Some(end) = response.windows(2).position(|b| b == b"\r\n") {
            let mut fields = response[..end].split(|b| *b == b' ');
            if matches!(fields.next(), Some(b"HTTP/1.1" | b"HTTP/1.0"))
                && fields.next().is_some_and(|code| {
                    code.len() == 3 && code[0] == b'2' && code.iter().all(u8::is_ascii_digit)
                })
            {
                return Ok(());
            }
            break;
        }
        if complete || error {
            break;
        }
    }
    Err("The phone did not accept this file.".into())
}
unsafe fn transfer(
    ep: Obj,
    id: &str,
    key: &str,
    path: &Path,
    sender: &str,
    mime: &str,
) -> Result<(), String> {
    let conn = connect(ep, id, key)?;
    let mut file = File::open(path).map_err(|_| "Could not open the file.")?;
    let meta = file
        .metadata()
        .map_err(|_| "Could not read the file size.")?;
    if !meta.is_file() {
        return Err("Select a regular file.".into());
    }
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Invalid file name.")?;
    let remain = meta.len();
    send(&conn, &header(filename, sender, mime, remain))?;
    let mut limited = (&mut file).take(remain);
    let mut chunk = vec![0; CHUNK];
    while limited.limit() > 0 {
        let n = limited
            .read(&mut chunk)
            .map_err(|_| "Could not read the file.")?;
        if n == 0 {
            return Err("The file changed during transfer.".into());
        }
        send(&conn, &chunk[..n])?;
    }
    acknowledge(&conn)
}
pub(super) fn to_phone(
    name: &str,
    domain: &str,
    id: &str,
    key: &str,
    path: &Path,
    sender: &str,
    mime: &str,
) -> Result<(), String> {
    let name = CString::new(name).map_err(|_| "Invalid phone name.")?;
    let domain = CString::new(domain).map_err(|_| "Invalid service domain.")?;
    unsafe {
        let ep = nw_endpoint_create_bonjour_service(
            name.as_ptr(),
            PHONE_TYPE.as_ptr().cast(),
            domain.as_ptr(),
        );
        transfer(ep, id, key, path, sender, mime)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headers_carry_exact_length_and_escape_names() {
        let head =
            String::from_utf8(header("ảnh test.png", "A\r\nB", "image/png", 524289)).unwrap();
        assert!(head.starts_with("POST /receive HTTP/1.1\r\n"));
        assert!(head.contains("Content-Length: 524289\r\n"));
        assert!(head.contains("X-Roost-Name: %E1%BA%A3nh%20test%2Epng\r\n"));
        assert!(head.ends_with("X-Roost-From: A%0D%0AB\r\n\r\n"));
    }
}
