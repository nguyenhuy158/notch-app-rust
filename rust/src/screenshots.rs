use crate::language::localized;
use cocoa::base::{id, nil, BOOL, NO, YES};
use cocoa::foundation::NSString;
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::{c_void, CStr, OsStr};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const PREF: &str = "screenshotsToTray";
const TRAY_PREF: &str = "showTray";
const CLASS: &str = "RoostRustScreenshotWatcher";
const APP_ID: &str = "com.apple.screencaptureui";
const SERVICES: [&[u8]; 2] = [b"screencapture", b"screencaptureui"];
const INTERVAL: f64 = 0.5;
const TOLERANCE: f64 = 0.2;
const CAPTURE_WINDOW: Duration = Duration::from_secs(4);
const RUNNING_APPS: &str = "runningApplications";
const OBSERVE_NEW_AND_OLD: usize = 3;
const POLL_MODE: &str = "kCFRunLoopCommonModes";
const PNG: &str = "public.png";
const TIFF: &str = "public.tiff";
const EXTRA_TYPES: [&str; 6] = [
    "public.html",
    "public.utf8-plain-text",
    "public.file-url",
    "public.url",
    "public.rtf",
    "org.chromium.source-url",
];
const PREDICATE: &str = "kMDItemIsScreenCapture == 1 AND kMDItemFSCreationDate >= %@";
const CAPTURE_PREFIX: &str = "Screenshot ";
const VI_PREFIX: &str = "Ảnh chụp ";
const CAPTURE_SUBFOLDER: &str = "Roost/Screenshots";
const RETENTION: Duration = Duration::from_secs(3 * 24 * 60 * 60);
const APPLICATION_SUPPORT: usize = 14;
const USER_DOMAIN: usize = 1;
const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;
const BITMAP_PNG: usize = 4;
const UUID_LENGTH: usize = 36;
const DATE_FORMAT: &str = "yyyy-MM-dd 'at' HH.mm.ss";

#[link(name = "proc")]
extern "C" {
    fn proc_listallpids(buffer: *mut c_void, bytes: i32) -> i32;
    fn proc_name(pid: i32, buffer: *mut c_void, len: u32) -> i32;
}
extern "C" {
    static NSMetadataQueryDidFinishGatheringNotification: id;
    static NSMetadataQueryDidUpdateNotification: id;
    static NSMetadataQueryUserHomeScope: id;
    static NSMetadataItemPathKey: id;
    static NSWorkspaceDidLaunchApplicationNotification: id;
    static NSWorkspaceDidTerminateApplicationNotification: id;
    static NSWorkspaceApplicationKey: id;
}
type Add = unsafe fn(id) -> bool;
struct Watch {
    target: id,
    query: id,
    timer: id,
    board: id,
    folder: PathBuf,
    seen: HashSet<PathBuf>,
    change: isize,
    recent: Option<Instant>,
    add: Add,
}
thread_local! {static WATCH:RefCell<Option<Watch>>=const{RefCell::new(None)};}
unsafe fn ns(s: &str) -> id {
    let i = NSString::alloc(nil).init_str(s);
    msg_send![i, autorelease]
}
unsafe fn default_on(key: &str) -> bool {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let val: id = msg_send![defaults,objectForKey:ns(key)];
    val == nil || {
        let b: BOOL = msg_send![val, boolValue];
        b == YES
    }
}
pub unsafe fn enabled() -> bool {
    default_on(PREF)
}
pub unsafe fn set_enabled(on: bool) {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let _: () = msg_send![defaults,setBool:if on{YES}else{NO} forKey:ns(PREF)];
    configure()
}
unsafe fn path_from_url(url: id) -> Option<PathBuf> {
    if url == nil {
        return None;
    }
    let raw: *const i8 = msg_send![url, fileSystemRepresentation];
    if raw.is_null() {
        return None;
    }
    Some(PathBuf::from(OsStr::from_bytes(
        CStr::from_ptr(raw).to_bytes(),
    )))
}
unsafe fn capture_folder() -> Option<PathBuf> {
    let fm: id = msg_send![class!(NSFileManager), defaultManager];
    let locations: id = msg_send![fm,URLsForDirectory:APPLICATION_SUPPORT inDomains:USER_DOMAIN];
    let first: id = msg_send![locations, firstObject];
    path_from_url(first).map(|p| p.join(CAPTURE_SUBFOLDER))
}
unsafe fn file_url(p: &Path) -> id {
    let Ok(bytes) = std::ffi::CString::new(p.as_os_str().as_bytes()) else {
        return nil;
    };
    msg_send![class!(NSURL),fileURLWithFileSystemRepresentation:bytes.as_ptr() isDirectory:NO relativeToURL:nil]
}
fn owned_capture(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(OsStr::to_str) else {
        return false;
    };
    let Some(name) = name.strip_suffix(".png") else {
        return false;
    };
    if !name.starts_with(CAPTURE_PREFIX) && !name.starts_with(VI_PREFIX) {
        return false;
    }
    let Some((_, uuid)) = name.rsplit_once(" - ") else {
        return false;
    };
    uuid.len() == UUID_LENGTH
        && uuid.bytes().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
fn cleanup(folder: &Path, kept: &HashSet<PathBuf>, now: SystemTime) {
    let Ok(files) = fs::read_dir(folder) else {
        return;
    };
    for f in files.flatten() {
        let path = f.path();
        if !owned_capture(&path) || kept.contains(&path) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if meta
            .created()
            .and_then(|t| now.duration_since(t).map_err(std::io::Error::other))
            .is_ok_and(|d| d > RETENTION)
        {
            let _ = fs::remove_file(&path);
        }
    }
}
fn write_png(folder: &Path, name: &str, bytes: &[u8]) -> Option<PathBuf> {
    const HEADER: &[u8] = b"\x89PNG\r\n\x1a\n";
    if !bytes.starts_with(HEADER) {
        return None;
    }
    let path = folder.join(name);
    if !owned_capture(&path) || path.parent() != Some(folder) {
        return None;
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR)
        .create(folder)
        .ok()?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(&path)
        .ok()?;
    if file.write_all(bytes).is_err() {
        drop(file);
        let _ = fs::remove_file(&path);
        return None;
    }
    Some(path)
}
fn capture_process_running() -> bool {
    unsafe {
        let count = proc_listallpids(std::ptr::null_mut(), 0);
        if count <= 0 {
            return false;
        }
        const SPARE: usize = 16;
        let mut pids = vec![0i32; count as usize + SPARE];
        let got = proc_listallpids(
            pids.as_mut_ptr().cast(),
            (pids.len() * size_of::<i32>()) as i32,
        );
        pids.iter().take(got.max(0) as usize).any(|pid| {
            let mut name = [0u8; 128];
            let len = proc_name(*pid, name.as_mut_ptr().cast(), name.len() as u32);
            len > 0
                && SERVICES
                    .contains(&&name[..name.iter().position(|c| *c == 0).unwrap_or(name.len())])
        })
    }
}
unsafe fn capture_active(recent: Option<Instant>) -> bool {
    if recent.is_some_and(|time| time.elapsed() < CAPTURE_WINDOW) {
        return true;
    }
    let apps: id =
        msg_send![class!(NSRunningApplication),runningApplicationsWithBundleIdentifier:ns(APP_ID)];
    let n: usize = msg_send![apps, count];
    n > 0 || capture_process_running()
}
unsafe fn image_types(board: id) -> Option<&'static str> {
    let types: id = msg_send![board, types];
    if types == nil {
        return None;
    }
    let has = |name: &str| -> bool {
        let b: BOOL = msg_send![types,containsObject:ns(name)];
        b == YES
    };
    if EXTRA_TYPES.iter().any(|x| has(x)) {
        return None;
    }
    [PNG, TIFF].into_iter().find(|x| has(x))
}
unsafe fn capture_name() -> String {
    let formatter: id = msg_send![class!(NSDateFormatter), new];
    let _: () = msg_send![formatter,setDateFormat:ns(DATE_FORMAT)];
    let date: id = msg_send![class!(NSDate), date];
    let stamp: id = msg_send![formatter,stringFromDate:date];
    let uuid: id = msg_send![class!(NSUUID), UUID];
    let uuid: id = msg_send![uuid, UUIDString];
    let read = |x: id| -> String {
        let raw: *const i8 = msg_send![x, UTF8String];
        CStr::from_ptr(raw).to_string_lossy().into_owned()
    };
    let prefix = localized(VI_PREFIX, CAPTURE_PREFIX);
    let file = format!("{}{} - {}.png", read(prefix), read(stamp), read(uuid));
    let _: () = msg_send![formatter, release];
    file
}
unsafe fn clipboard(w: &mut Watch, active: impl FnOnce(Option<Instant>) -> bool) {
    let count: isize = msg_send![w.board, changeCount];
    if count == w.change {
        return;
    }
    w.change = count;
    let Some(kind) = image_types(w.board) else {
        return;
    };
    if !active(w.recent) {
        return;
    }
    let bytes: id = msg_send![w.board,dataForType:ns(kind)];
    if bytes == nil {
        return;
    }
    let png = if kind == TIFF {
        let bitmap: id = msg_send![class!(NSBitmapImageRep),imageRepWithData:bytes];
        if bitmap == nil {
            return;
        }
        let opts: id = msg_send![class!(NSDictionary), dictionary];
        msg_send![bitmap,representationUsingType:BITMAP_PNG properties:opts]
    } else {
        bytes
    };
    if png == nil {
        return;
    }
    let len: usize = msg_send![png, length];
    if len == 0 {
        return;
    }
    let p: *const u8 = msg_send![png, bytes];
    if p.is_null() {
        return;
    }
    if let Some(path) = write_png(
        &w.folder,
        &capture_name(),
        std::slice::from_raw_parts(p, len),
    ) {
        let url = file_url(&path);
        if url != nil && (w.add)(url) {
            w.seen.insert(path);
        } else {
            let _ = fs::remove_file(path);
        }
    }
}
unsafe fn record_path(w: &mut Watch, path: PathBuf) {
    if !path.is_file() || w.seen.contains(&path) {
        return;
    }
    let url = file_url(&path);
    if url != nil && (w.add)(url) {
        w.seen.insert(path);
    }
}
extern "C" fn tick(_: &Object, _: Sel, _: id) {
    WATCH.with_borrow_mut(|w| {
        if let Some(w) = w {
            unsafe {
                clipboard(w, |s| capture_active(s));
            }
        }
    })
}
extern "C" fn changed(_: &Object, _: Sel, note: id) {
    unsafe {
        let info: id = msg_send![note, userInfo];
        if info == nil {
            return;
        }
        let app: id = msg_send![info,objectForKey:NSWorkspaceApplicationKey];
        if app == nil {
            return;
        }
        let bundle: id = msg_send![app, bundleIdentifier];
        if bundle == nil {
            return;
        }
        let b: BOOL = msg_send![bundle,isEqualToString:ns(APP_ID)];
        if b == YES {
            WATCH.with_borrow_mut(|w| {
                if let Some(w) = w {
                    w.recent = Some(Instant::now());
                }
            });
        }
    }
}
extern "C" fn active_signal(_: &Object, _: Sel, _: id) {
    WATCH.with_borrow_mut(|w| {
        if let Some(w) = w {
            w.recent = Some(Instant::now());
        }
    });
}

extern "C" fn observed(this: &Object, _: Sel, _: id, _: id, change: id, _: *mut c_void) {
    unsafe {
        for field in ["new", "old"] {
            let apps: id = msg_send![change,objectForKey:ns(field)];
            if apps == nil {
                continue;
            }
            let array: BOOL = msg_send![apps,isKindOfClass:class!(NSArray)];
            if array == NO {
                continue;
            }
            let total: usize = msg_send![apps, count];
            for i in 0..total {
                let app: id = msg_send![apps,objectAtIndex:i];
                let bundle: id = msg_send![app, bundleIdentifier];
                if bundle == nil {
                    continue;
                }
                let matched: BOOL = msg_send![bundle,isEqualToString:ns(APP_ID)];
                if matched == YES {
                    let _: () = msg_send![this,performSelectorOnMainThread:sel!(captureActive:) withObject:nil waitUntilDone:NO];
                    return;
                }
            }
        }
    }
}
extern "C" fn collect(_: &Object, _: Sel, note: id) {
    unsafe {
        WATCH.with_borrow_mut(|w| {
            let Some(w) = w else {
                return;
            };
            let q: id = msg_send![note, object];
            if q != w.query {
                return;
            }
            let _: () = msg_send![q, disableUpdates];
            let results: id = msg_send![q, results];
            let n: usize = msg_send![results, count];
            for i in 0..n {
                let item: id = msg_send![results,objectAtIndex:i];
                let name: id = msg_send![item,valueForAttribute:NSMetadataItemPathKey];
                if name != nil {
                    let u: id = msg_send![class!(NSURL),fileURLWithPath:name];
                    if let Some(path) = path_from_url(u) {
                        record_path(w, path);
                    }
                }
            }
            let _: () = msg_send![q, enableUpdates];
        });
    }
}
fn target_class() -> &'static Class {
    use std::sync::OnceLock;
    static C: OnceLock<&'static Class> = OnceLock::new();
    C.get_or_init(|| unsafe {
        let mut d = ClassDecl::new(CLASS, class!(NSObject)).unwrap();
        for (s, f) in [
            (sel!(captureTick:), tick as extern "C" fn(&Object, Sel, id)),
            (sel!(captureAgent:), changed),
            (sel!(captureActive:), active_signal),
            (sel!(captureFound:), collect),
        ] {
            d.add_method(s, f);
        }
        d.add_method(
            sel!(observeValueForKeyPath:ofObject:change:context:),
            observed as extern "C" fn(&Object, Sel, id, id, id, *mut c_void),
        );
        d.register()
    })
}
unsafe fn centers() -> (id, id) {
    let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    (
        msg_send![class!(NSNotificationCenter), defaultCenter],
        msg_send![workspace, notificationCenter],
    )
}
unsafe fn start(scope: id, board: id, folder: PathBuf, add: Add) {
    if WATCH.with_borrow(Option::is_some) {
        return;
    }
    let target: id = msg_send![target_class(), new];
    let q: id = msg_send![class!(NSMetadataQuery), new];
    let scopes: id = msg_send![class!(NSArray),arrayWithObject:scope];
    let _: () = msg_send![q,setSearchScopes:scopes];
    let date: id = msg_send![class!(NSDate), date];
    let args: id = msg_send![class!(NSArray),arrayWithObject:date];
    let predicate: id =
        msg_send![class!(NSPredicate),predicateWithFormat:ns(PREDICATE) argumentArray:args];
    let _: () = msg_send![q,setPredicate:predicate];
    let (center, ws) = centers();
    let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let _: () = msg_send![workspace,addObserver:target forKeyPath:ns(RUNNING_APPS) options:OBSERVE_NEW_AND_OLD context:std::ptr::null_mut::<c_void>()];
    for name in [
        NSMetadataQueryDidFinishGatheringNotification,
        NSMetadataQueryDidUpdateNotification,
    ] {
        let _: () =
            msg_send![center,addObserver:target selector:sel!(captureFound:) name:name object:q];
    }
    for name in [
        NSWorkspaceDidLaunchApplicationNotification,
        NSWorkspaceDidTerminateApplicationNotification,
    ] {
        let _: () =
            msg_send![ws,addObserver:target selector:sel!(captureAgent:) name:name object:nil];
    }
    let t: id = msg_send![class!(NSTimer),timerWithTimeInterval:INTERVAL target:target selector:sel!(captureTick:) userInfo:nil repeats:YES];
    let _: () = msg_send![t,setTolerance:TOLERANCE];
    let timer: id = msg_send![t, retain];
    let board: id = msg_send![board, retain];
    let change: isize = msg_send![board, changeCount];
    WATCH.replace(Some(Watch {
        target,
        query: q,
        timer,
        board,
        folder,
        seen: HashSet::new(),
        change,
        recent: None,
        add,
    }));
    let r: id = msg_send![class!(NSRunLoop), mainRunLoop];
    let _: () = msg_send![r,addTimer:t forMode:ns(POLL_MODE)];
    let _: BOOL = msg_send![q, startQuery];
}
pub unsafe fn stop() {
    let Some(w) = WATCH.take() else {
        return;
    };
    let (center, ws) = centers();
    let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let _: () = msg_send![workspace,removeObserver:w.target forKeyPath:ns(RUNNING_APPS)];
    for c in [center, ws] {
        let _: () = msg_send![c,removeObserver:w.target];
    }
    let _: () = msg_send![w.timer, invalidate];
    let _: () = msg_send![w.query, stopQuery];
    for o in [w.timer, w.query, w.target, w.board] {
        let _: () = msg_send![o, release];
    }
}
unsafe fn add_to_tray(url: id) -> bool {
    let added = crate::tray::add_url(url);
    if added {
        crate::pet::react(crate::pet::Reaction::Surprise);
        crate::tabs::refresh_visible_shelf();
    }
    added
}

pub unsafe fn configure() {
    if !enabled() || !default_on(TRAY_PREF) {
        stop();
        return;
    }
    if WATCH.with_borrow(Option::is_some) {
        return;
    }
    let Some(folder) = capture_folder() else {
        return;
    };
    if folder.is_dir() {
        cleanup(&folder, &crate::tray::kept_paths(), SystemTime::now());
    }
    let board: id = msg_send![class!(NSPasteboard), generalPasteboard];
    start(NSMetadataQueryUserHomeScope, board, folder, add_to_tray);
}

#[cfg(test)]
mod tests {
    use super::*;
    use cocoa::foundation::NSAutoreleasePool;

    const FILENAME: &str = "Screenshot fixture - 10000000-0000-4000-8000-000000000001.png";
    const SECOND_NAME: &str = "Ảnh chụp fixture - 10000000-0000-4000-8000-000000000002.png";
    const BYTES: &[u8] = b"\x89PNG\r\n\x1a\nfixture";
    thread_local! {static ADDED:RefCell<Vec<PathBuf>>=const{RefCell::new(Vec::new())};}

    unsafe fn remember(url: id) -> bool {
        ADDED.with_borrow_mut(|v| v.push(path_from_url(url).unwrap()));
        true
    }
    fn folder(prefix: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "notch-{prefix}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        p
    }
    #[test]
    fn keeps_shelf_files_and_only_expires_owned_clipboard_files() {
        let folder = folder("screenshot-retention");
        let kept = write_png(&folder, FILENAME, BYTES).unwrap();
        let expired = write_png(&folder, SECOND_NAME, BYTES).unwrap();
        let other = folder.join("Screenshot my drawing.png");
        fs::write(&other, BYTES).unwrap();
        assert!(write_png(&folder, FILENAME, BYTES).is_none());
        assert!(write_png(&folder, "/tmp/escape.png", BYTES).is_none());
        cleanup(
            &folder,
            &HashSet::from([kept.clone()]),
            SystemTime::now() + RETENTION + Duration::from_secs(2),
        );
        assert!(kept.exists() && other.exists());
        assert!(!expired.exists());
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn private_pasteboard_only_files_new_captures_with_image_provenance() {
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let folder = folder("screenshot-events");
            let pb: id = msg_send![class!(NSPasteboard), pasteboardWithUniqueName];
            let png: id = msg_send![class!(NSData),dataWithBytes:BYTES.as_ptr() length:BYTES.len()];
            let put = |extra: bool| {
                let _: isize = msg_send![pb, clearContents];
                let _: BOOL = msg_send![pb,setData:png forType:ns(PNG)];
                if extra {
                    let _: BOOL = msg_send![pb,setString:ns("fixture") forType:ns("public.html")];
                }
            };
            put(false);
            let change: isize = msg_send![pb, changeCount];
            let mut state = Watch {
                target: nil,
                query: nil,
                timer: nil,
                board: pb,
                folder: folder.clone(),
                seen: HashSet::new(),
                change,
                recent: None,
                add: remember,
            };
            ADDED.with_borrow_mut(Vec::clear);
            clipboard(&mut state, |_| panic!("pre-existing clipboard inspected"));
            put(true);
            clipboard(&mut state, |_| panic!("mixed clipboard inspected"));
            put(false);
            clipboard(&mut state, |_| false);
            assert!(ADDED.with_borrow(Vec::is_empty));
            put(false);
            clipboard(&mut state, |_| true);
            clipboard(&mut state, |_| panic!("duplicate processing"));
            let png = ADDED.with_borrow(|v| {
                assert_eq!(v.len(), 1);
                v[0].clone()
            });
            assert!(owned_capture(&png));
            assert_eq!(fs::read(&png).unwrap(), BYTES);
            let fixture = folder.join("screenshot-file.png");
            fs::write(&fixture, BYTES).unwrap();
            record_path(&mut state, folder.join("vanished.png"));
            record_path(&mut state, fixture.clone());
            record_path(&mut state, fixture.clone());
            assert_eq!(ADDED.with_borrow(|v| v.clone()), [png, fixture]);
            let _: () = msg_send![pb, releaseGlobally];
            fs::remove_dir_all(folder).unwrap();
            let _: () = msg_send![pool, drain];
        }
    }
}
