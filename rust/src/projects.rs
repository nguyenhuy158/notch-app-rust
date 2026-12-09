use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use cocoa::base::BOOL;
use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    path::PathBuf,
};
#[path = "../../shared/project_workspaces.rs"]
mod model;
mod panel;
use model::Project;

const KEY: &str = "projects.workspaces.v1";
const TERMINAL: &str = "com.apple.Terminal";
const OPEN: &str = "/usr/bin/open";
const NO_UI_OR_MOUNT: usize = 0x100 | 0x200;
const EDITORS: &[(&str, &str)] = &[
    ("com.microsoft.VSCode", "Visual Studio Code"),
    ("com.todesktop.230313mzl4w4u92", "Cursor"),
    ("dev.zed.Zed", "Zed"),
    ("com.exafunction.windsurf", "Windsurf"),
    ("com.sublimetext.4", "Sublime Text"),
    ("com.panic.Nova", "Nova"),
    ("com.apple.dt.Xcode", "Xcode"),
];
#[derive(Default)]
struct State {
    projects: Vec<Project>,
    selected: Option<String>,
    query: String,
    message: String,
    draft: bool,
    launching: bool,
}
thread_local! {static STATE:RefCell<State>=RefCell::new(unsafe{load()});}
unsafe fn ns(s: &str) -> id {
    let s = NSString::alloc(nil).init_str(s);
    msg_send![s, autorelease]
}
unsafe fn text(s: id) -> String {
    if s == nil {
        return String::new();
    }
    let p: *const std::ffi::c_char = msg_send![s, UTF8String];
    if p.is_null() {
        return String::new();
    }
    CStr::from_ptr(p).to_string_lossy().into_owned()
}
unsafe fn l(vi: &str, en: &str) -> id {
    crate::language::localized(vi, en)
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn bytes(data: id) -> Vec<u8> {
    if data == nil {
        return vec![];
    }
    let len: usize = msg_send![data, length];
    let ptr: *const u8 = msg_send![data, bytes];
    if ptr.is_null() || len == 0 {
        vec![]
    } else {
        std::slice::from_raw_parts(ptr, len).to_vec()
    }
}
unsafe fn data(b: &[u8]) -> id {
    msg_send![class!(NSData),dataWithBytes:b.as_ptr() length:b.len()]
}
unsafe fn load() -> State {
    let raw: id = msg_send![defaults(),dataForKey:ns(KEY)];
    let projects: Vec<Project> = serde_json::from_slice(&bytes(raw)).unwrap_or_default();
    let selected = projects.first().map(|p| p.id.clone());
    State {
        projects,
        selected,
        ..Default::default()
    }
}
unsafe fn persist(s: &State) {
    if let Ok(b) = serde_json::to_vec(&s.projects) {
        let _: () = msg_send![defaults(),setObject:data(&b) forKey:ns(KEY)];
    }
}
fn selected() -> Option<Project> {
    STATE.with_borrow(|s| {
        s.projects
            .iter()
            .find(|p| Some(&p.id) == s.selected.as_ref())
            .cloned()
    })
}
unsafe fn url(s: &str) -> id {
    msg_send![class!(NSURL),URLWithString:ns(s)]
}
unsafe fn path(u: id) -> String {
    if u == nil {
        return String::new();
    }
    let v: id = msg_send![u, path];
    text(v)
}
unsafe fn uri(u: id) -> String {
    let v: id = msg_send![u, absoluteString];
    text(v)
}
unsafe fn folder(p: &Project) -> id {
    if let Some(b) = p.bookmark.as_ref().and_then(|s| STANDARD.decode(s).ok()) {
        let mut stale = NO;
        let u: id = msg_send![class!(NSURL),URLByResolvingBookmarkData:data(&b) options:NO_UI_OR_MOUNT relativeToURL:nil bookmarkDataIsStale:&mut stale error:std::ptr::null_mut::<id>()];
        if u != nil {
            return u;
        }
    }
    url(&p.folder)
}
unsafe fn bookmark(u: id) -> Option<String> {
    let d: id = msg_send![u,bookmarkDataWithOptions:0usize includingResourceValuesForKeys:nil relativeToURL:nil error:std::ptr::null_mut::<id>()];
    (d != nil).then(|| STANDARD.encode(bytes(d)))
}
unsafe fn valid_folder(u: id) -> bool {
    if u == nil {
        return false;
    }
    let file: BOOL = msg_send![u, isFileURL];
    if file == NO {
        return false;
    }
    let v: id = msg_send![u, path];
    let package: BOOL = msg_send![workspace(),isFilePackageAtPath:v];
    package == NO && PathBuf::from(text(v)).is_dir()
}
unsafe fn workspace() -> id {
    msg_send![class!(NSWorkspace), sharedWorkspace]
}
unsafe fn app(identifier: &str) -> id {
    msg_send![workspace(),URLForApplicationWithBundleIdentifier:ns(identifier)]
}
unsafe fn valid_link(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    let u = url(s);
    if u == nil {
        return false;
    }
    let scheme: id = msg_send![u, scheme];
    let host: id = msg_send![u, host];
    matches!(text(scheme).to_ascii_lowercase().as_str(), "http" | "https") && !text(host).is_empty()
}
unsafe fn add_folders(urls: id) -> bool {
    if urls == nil {
        return false;
    }
    let count: usize = msg_send![urls, count];
    let mut first = None;
    STATE.with_borrow_mut(|s| {
        for i in 0..count {
            let u: id = msg_send![urls,objectAtIndex:i];
            if !valid_folder(u) {
                continue;
            }
            let u: id = msg_send![u, URLByResolvingSymlinksInPath];
            let u: id = msg_send![u, URLByStandardizingPath];
            let current = std::fs::canonicalize(path(u)).ok();
            let id = if let Some(p) = s.projects.iter().find(|p| {
                current.is_some() && std::fs::canonicalize(path(folder(p))).ok() == current
            }) {
                p.id.clone()
            } else {
                let uuid: id = msg_send![class!(NSUUID), UUID];
                let uid: id = msg_send![uuid, UUIDString];
                let id = text(uid);
                let last: id = msg_send![u, lastPathComponent];
                s.projects.insert(
                    0,
                    Project {
                        id: id.clone(),
                        name: text(last),
                        folder: uri(u),
                        bookmark: bookmark(u),
                        editor_id: EDITORS
                            .iter()
                            .find(|(id, _)| app(id) != nil)
                            .map(|(id, _)| id.to_string()),
                        ..Default::default()
                    },
                );
                id
            };
            first.get_or_insert(id);
        }
        if let Some(id) = first.as_ref() {
            s.selected = Some(id.clone());
            s.query.clear();
            s.message.clear();
            s.draft = false;
            persist(s);
        }
    });
    if first.is_some() {
        panel::present();
        true
    } else {
        false
    }
}
unsafe fn board_urls(board: id) -> id {
    let classes: id = msg_send![class!(NSArray),arrayWithObject:class!(NSURL)];
    msg_send![board,readObjectsForClasses:classes options:nil]
}
pub(crate) unsafe fn board_has_folders(board: id) -> bool {
    let modifiers: usize = msg_send![class!(NSEvent), modifierFlags];
    if modifiers & (1 << 19) != 0 {
        return false;
    }
    let urls = board_urls(board);
    if urls == nil {
        return false;
    }
    let n: usize = msg_send![urls, count];
    (0..n).any(|i| {
        let u: id = msg_send![urls,objectAtIndex:i];
        valid_folder(u)
    })
}
pub(crate) unsafe fn drop_from(board: id) -> bool {
    let urls = board_urls(board);
    if !add_folders(urls) {
        return false;
    }
    let count: usize = msg_send![urls, count];
    for i in 0..count {
        let u: id = msg_send![urls,objectAtIndex:i];
        if !valid_folder(u) {
            crate::tray::add_url(u);
        }
    }
    true
}
pub(crate) use panel::{close, draw, install, layout, opened, present, toggle};
