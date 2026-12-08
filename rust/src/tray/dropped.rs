use super::*;
use cocoa::foundation::NSAutoreleasePool;
use std::ffi::{c_void, CStr};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const WEB: &str = "public.url";
const TEXT: &str = "public.utf8-plain-text";
const IMAGE: &str = "public.image";
const PLAIN: &str = "public.plain-text";
const TYPES: [&str; 12] = [
    FILE_URL,
    WEB,
    TEXT,
    "public.png",
    "public.jpeg",
    "public.tiff",
    "com.compuserve.gif",
    "org.webmproject.webp",
    "public.heic",
    "com.microsoft.bmp",
    "public.svg-image",
    "public.utf16-external-plain-text",
];
const WEB_EXTENSIONS: [&str; 9] = [
    "png", "jpg", "jpeg", "gif", "webp", "heic", "tiff", "bmp", "svg",
];
const TITLE_LENGTH: usize = 40;
const DOWNLOAD_TIMEOUT: f64 = 15.;
const HTTP_OK: isize = 200;
const APPLICATION_SUPPORT: usize = 14;
const USER_DOMAIN: usize = 1;
const WEBLOC: &str = "webloc";
const NOTE: &str = "txt";
const DIRECTORY: &str = "Roost Rust/Dropped";

extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        run: extern "C" fn(*mut c_void),
    );
}
enum Item {
    File(PathBuf),
    Picture(Vec<u8>, String),
    Web(String),
    Text(String),
}
unsafe fn value(object: id) -> Option<String> {
    if object == nil {
        return None;
    }
    let bytes: *const libc::c_char = msg_send![object, UTF8String];
    (!bytes.is_null()).then(|| CStr::from_ptr(bytes).to_string_lossy().into_owned())
}
pub(crate) unsafe fn registered_types() -> id {
    let list: id = msg_send![class!(NSMutableArray), array];
    for name in TYPES {
        let _: () = msg_send![list,addObject:string(name)];
    }
    let available: id = msg_send![class!(NSImage), imageTypes];
    let _: () = msg_send![list,addObjectsFromArray:available];
    list
}
unsafe fn bytes(data: id) -> Option<Vec<u8>> {
    if data == nil {
        return None;
    }
    let length: usize = msg_send![data, length];
    let ptr: *const u8 = msg_send![data, bytes];
    (length > 0 && !ptr.is_null()).then(|| std::slice::from_raw_parts(ptr, length).to_vec())
}
unsafe fn read(item: id) -> Option<Item> {
    let file: id = msg_send![item,stringForType:string(FILE_URL)];
    if file != nil {
        let url: id = msg_send![class!(NSURL),URLWithString:file];
        let valid: BOOL = msg_send![url, isFileURL];
        return (valid == YES).then(|| Item::File(path_key(url).into()));
    }
    let offered: id = msg_send![item, types];
    let count: usize = msg_send![offered, count];
    let mut text_type = nil;
    for i in 0..count {
        let name: id = msg_send![offered,objectAtIndex:i];
        let typ: id = msg_send![class!(UTType),typeWithIdentifier:name];
        if typ == nil {
            continue;
        }
        let conforms = |identifier: &str| {
            let parent: id = msg_send![class!(UTType),typeWithIdentifier:string(identifier)];
            let yes: BOOL = msg_send![typ,conformsToType:parent];
            yes == YES
        };
        if conforms(IMAGE) {
            let ext: id = msg_send![typ, preferredFilenameExtension];
            let data: id = msg_send![item,dataForType:name];
            if let Some(data) = bytes(data) {
                return Some(Item::Picture(
                    data,
                    value(ext).unwrap_or_else(|| "png".into()),
                ));
            }
        } else if conforms(PLAIN) && text_type == nil {
            text_type = name;
        }
    }
    let url: id = msg_send![item,stringForType:string(WEB)];
    if let Some(web) = value(url) {
        return valid_web(&web).map(|_| Item::Web(web));
    }
    if text_type == nil {
        return None;
    }
    let text: id = msg_send![item,stringForType:text_type];
    value(text).filter(|s| !s.trim().is_empty()).map(Item::Text)
}
unsafe fn valid_web(s: &str) -> Option<id> {
    let url: id = msg_send![class!(NSURL),URLWithString:string(s)];
    if url == nil {
        return None;
    }
    let scheme: id = msg_send![url, scheme];
    let host: id = msg_send![url, host];
    let scheme = value(scheme)?;
    (host != nil && (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")))
        .then_some(url)
}
unsafe fn folder() -> Option<PathBuf> {
    let fm: id = msg_send![class!(NSFileManager), defaultManager];
    let urls: id = msg_send![fm,URLsForDirectory:APPLICATION_SUPPORT inDomains:USER_DOMAIN];
    let url: id = msg_send![urls, firstObject];
    (url != nil).then(|| PathBuf::from(path_key(url)).join(DIRECTORY))
}
fn write_unique(folder: &Path, name: &str, ext: &str, data: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let clean: String = name
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '/' | ':') || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .take(48)
        .collect();
    let base = if clean.trim_matches('.').is_empty() {
        "Drop"
    } else {
        &clean
    };
    if ext.is_empty() || !ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    for i in 1.. {
        let name = if i == 1 {
            format!("{base}.{ext}")
        } else {
            format!("{base} {i}.{ext}")
        };
        let path = folder.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(err) = file.write_all(data) {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(err);
                }
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}
unsafe fn webloc(folder: &Path, url: id) -> Option<PathBuf> {
    let absolute: id = msg_send![url, absoluteString];
    let host: id = msg_send![url, host];
    let host = value(host)?;
    let dict: id =
        msg_send![class!(NSDictionary),dictionaryWithObject:absolute forKey:string("URL")];
    const XML: usize = 100;
    let data: id = msg_send![class!(NSPropertyListSerialization),dataWithPropertyList:dict format:XML options:0usize error:std::ptr::null_mut::<id>()];
    write_unique(
        folder,
        host.strip_prefix("www.").unwrap_or(&host),
        WEBLOC,
        &bytes(data)?,
    )
    .ok()
}
unsafe fn download(url: id) -> Option<Vec<u8>> {
    let request: id = msg_send![class!(NSMutableURLRequest),requestWithURL:url cachePolicy:0usize timeoutInterval:DOWNLOAD_TIMEOUT];
    let _: () = msg_send![request,setValue:string("Roost") forHTTPHeaderField:string("User-Agent")];
    let mut response: id = nil;
    let data: id = msg_send![class!(NSURLConnection),sendSynchronousRequest:request returningResponse:&mut response error:std::ptr::null_mut::<id>()];
    if response == nil || data == nil {
        return None;
    }
    let http: BOOL = msg_send![response,isKindOfClass:class!(NSHTTPURLResponse)];
    if http == NO {
        return None;
    }
    let code: isize = msg_send![response, statusCode];
    if code != HTTP_OK {
        return None;
    }
    let image: id = msg_send![class!(NSImage), alloc];
    let image: id = msg_send![image,initWithData:data];
    if image == nil {
        return None;
    }
    let _: () = msg_send![image, release];
    bytes(data)
}
unsafe fn materialize(folder: &Path, item: Item, image_name: &str) -> Option<PathBuf> {
    match item {
        Item::File(path) => Some(path),
        Item::Picture(data, ext) => write_unique(folder, image_name, &ext, &data).ok(),
        Item::Text(text) => {
            if let Some(url) = valid_web(text.trim()) {
                return webloc(folder, url);
            }
            let title: String = text
                .lines()
                .map(str::trim)
                .find(|s| !s.is_empty())?
                .chars()
                .take(TITLE_LENGTH)
                .collect();
            write_unique(folder, &title, NOTE, text.as_bytes()).ok()
        }
        Item::Web(web) => {
            let url = valid_web(&web)?;
            let ext: id = msg_send![url, pathExtension];
            let ext = value(ext).unwrap_or_default().to_ascii_lowercase();
            if WEB_EXTENSIONS.contains(&ext.as_str()) {
                if let Some(data) = download(url) {
                    let stem: id = msg_send![url, URLByDeletingPathExtension];
                    let name: id = msg_send![stem, lastPathComponent];
                    return write_unique(
                        folder,
                        &value(name).unwrap_or_else(|| image_name.into()),
                        &ext,
                        &data,
                    )
                    .ok();
                }
            }
            webloc(folder, url)
        }
    }
}
extern "C" fn received(context: *mut c_void) {
    unsafe {
        let paths = Box::from_raw(context.cast::<Vec<PathBuf>>());
        let saved = bookmarks();
        let incoming: id = msg_send![class!(NSMutableArray), array];
        for path in paths.iter().filter_map(|p| p.to_str()) {
            let url: id = msg_send![class!(NSURL),fileURLWithPath:string(path)];
            let _: () = msg_send![incoming,addObject:url];
        }
        if add_files(saved, incoming) {
            save(saved);
            crate::tabs::refresh_visible_shelf();
        }
    }
}
pub(super) unsafe fn accept(board: id) -> bool {
    let items: id = msg_send![board, pasteboardItems];
    let count: usize = msg_send![items, count];
    let batch: Vec<_> = (0..count)
        .filter_map(|i| {
            let item: id = msg_send![items,objectAtIndex:i];
            read(item)
        })
        .collect();
    if batch.is_empty() {
        return false;
    }
    if batch.iter().all(|i| matches!(i, Item::File(_))) {
        return absorb(board);
    }
    let Some(folder) = folder() else {
        return false;
    };
    let formatter: id = msg_send![class!(NSDateFormatter), new];
    let _: () = msg_send![formatter,setDateFormat:string("yyyy-MM-dd HH.mm.ss")];
    let now: id = msg_send![class!(NSDate), date];
    let stamp: id = msg_send![formatter,stringFromDate:now];
    let name = format!(
        "{} {}",
        value(localized("Ảnh", "Image")).unwrap_or_default(),
        value(stamp).unwrap_or_default()
    );
    let _: () = msg_send![formatter, release];
    std::thread::spawn(move || {
        let pool = NSAutoreleasePool::new(nil);
        let paths: Vec<_> = batch
            .into_iter()
            .filter_map(|item| materialize(&folder, item, &name))
            .collect();
        if !paths.is_empty() {
            dispatch_async_f(
                (&raw const _dispatch_main_q).cast(),
                Box::into_raw(Box::new(paths)).cast(),
                received,
            );
        }
        let _: () = msg_send![pool, drain];
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    #[test]
    fn converts_mixed_pasteboard_items_and_recovers_failed_image_links() {
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let root = std::env::temp_dir().join(format!("notch-drops-{}", std::process::id()));
            fs::create_dir(&root).unwrap();
            let raw = "Studio/Note: one\nsecond line";
            let item: id = msg_send![class!(NSPasteboardItem), new];
            let _: BOOL = msg_send![item,setString:string(raw) forType:string(TEXT)];
            for name in ["Studio-Note- one.txt", "Studio-Note- one 2.txt"] {
                let stored = materialize(&root, read(item).unwrap(), "Image").unwrap();
                assert_eq!(stored, root.join(name));
                assert_eq!(fs::read_to_string(stored).unwrap(), raw);
            }
            let png = include_bytes!("../../../Resources/Beret/beret-mascot.png");
            let data: id = msg_send![class!(NSData),dataWithBytes:png.as_ptr() length:png.len()];
            let _: BOOL = msg_send![item,setData:data forType:string("public.png")];
            let picture = materialize(&root, read(item).unwrap(), "Image").unwrap();
            assert_eq!(fs::read(picture).unwrap(), png.as_slice());
            let _: () = msg_send![item, release];
            assert!(valid_web("file:///etc/hosts").is_none());
            let url = "https://www.example.org/docs?x=1&y=2";
            let link = materialize(&root, Item::Text(url.into()), "Image").unwrap();
            let dict: id = msg_send![class!(NSDictionary),dictionaryWithContentsOfFile:string(link.to_str().unwrap())];
            let saved: id = msg_send![dict,objectForKey:string("URL")];
            assert_eq!(value(saved).as_deref(), Some(url));
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = server.local_addr().unwrap().port();
            let handler = std::thread::spawn(move || {
                for payload in [png.as_slice(), b"invalid"] {
                    let (mut client, _) = server.accept().unwrap();
                    let mut reader = BufReader::new(&client);
                    let mut line = String::new();
                    loop {
                        line.clear();
                        if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                            break;
                        }
                    }
                    write!(
                        client,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    )
                    .unwrap();
                    client.write_all(payload).unwrap();
                }
            });
            for ext in ["png", WEBLOC] {
                let saved = materialize(
                    &root,
                    Item::Web(format!("http://127.0.0.1:{port}/sun.png")),
                    "Image",
                )
                .unwrap();
                assert_eq!(saved.extension().unwrap(), ext);
            }
            handler.join().unwrap();
            fs::remove_dir_all(root).unwrap();
            let _: () = msg_send![pool, drain];
        }
    }
}
