use super::*;
mod discovery;
mod flight;
mod pairs;
mod transport;
use crate::language::localized as l;
use cocoa::base::BOOL;
use pairs::Pair;
use std::{
    cell::{Cell, RefCell},
    ffi::{c_void, CStr},
    path::PathBuf,
    ptr::null_mut,
};
const PREF: &str = "portal.outboundEnabled";
const FORMAT: &str = "application/octet-stream";
const ALERT: f64 = 5.;
const FIRST_BUTTON: isize = 1000;
#[derive(Clone, PartialEq, Eq)]
struct Phone {
    name: String,
    domain: String,
    id: String,
}
thread_local! {
 static TARGET:Cell<id>=const{Cell::new(nil)};
 static BROWSER:Cell<*mut c_void>=const{Cell::new(null_mut())};
 static GENERATION:Cell<usize>=const{Cell::new(0)};
 static PAIRS:RefCell<Vec<Pair>>=const{RefCell::new(Vec::new())};
 static PHONES:RefCell<Vec<Phone>>=const{RefCell::new(Vec::new())};
 static STATUS:Cell<Status>=const{Cell::new(Status::Off)};
}
#[derive(Clone, Copy)]
enum Status {
    Off,
    Loading,
    Missing,
    Ready,
    Denied,
    Failed,
}
unsafe fn ns(s: &str) -> id {
    l(s, s)
}
unsafe fn text(v: id) -> String {
    if v == nil {
        return String::new();
    }
    let p: *const i8 = msg_send![v, UTF8String];
    if p.is_null() {
        String::new()
    } else {
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn enabled() -> bool {
    let b: BOOL = msg_send![defaults(),boolForKey:ns(PREF)];
    b == YES
}
extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_async_f(
        q: *const c_void,
        context: *mut c_void,
        callback: extern "C" fn(*mut c_void),
    );
}
fn main_queue(callback: impl FnOnce() + 'static + Send) {
    extern "C" fn run(ctx: *mut c_void) {
        unsafe {
            let boxed = Box::from_raw(ctx.cast::<Box<dyn FnOnce() + Send>>());
            boxed();
        }
    }
    let boxed: Box<Box<dyn FnOnce() + Send>> = Box::new(Box::new(callback));
    unsafe {
        dispatch_async_f(
            (&raw const _dispatch_main_q).cast(),
            Box::into_raw(boxed).cast(),
            run,
        );
    }
}
fn change(old: Option<Phone>, new: Option<Phone>) {
    PHONES.with_borrow_mut(|phones| {
        if let Some(old) = old {
            phones.retain(|p| p != &old)
        }
        if let Some(new) =
            new.filter(|p| PAIRS.with_borrow(|all| all.iter().any(|pair| pair.id == p.id)))
        {
            phones.retain(|x| x.id != new.id);
            phones.push(new);
            phones.sort_by(|a, b| a.name.cmp(&b.name));
        }
    });
}
unsafe fn sync() {
    let generation = GENERATION.get().wrapping_add(1);
    GENERATION.set(generation);
    discovery::stop(BROWSER.replace(null_mut()));
    PHONES.with_borrow_mut(Vec::clear);
    PAIRS.with_borrow_mut(Vec::clear);
    crate::tabs::refresh_visible_shelf();
    if !enabled() {
        STATUS.set(Status::Off);
        return;
    }
    STATUS.set(Status::Loading);
    std::thread::spawn(move || {
        let pairs = pairs::load();
        main_queue(move || {
            if GENERATION.get() != generation {
                return;
            }
            match pairs {
                Err(()) => STATUS.set(Status::Denied),
                Ok(p) if p.is_empty() => STATUS.set(Status::Missing),
                Ok(p) => {
                    PAIRS.with_borrow_mut(|s| *s = p);
                    let browser = discovery::begin(generation);
                    BROWSER.set(browser);
                    STATUS.set(if browser.is_null() {
                        Status::Failed
                    } else {
                        Status::Ready
                    });
                }
            }
        });
    });
}
unsafe fn status() -> id {
    match STATUS.get(){
 Status::Off=>l("Bật để tìm iPhone đã ghép đôi với Roost trên mạng cục bộ. Mở RoostPortal trên iPhone, rồi bấm chuột phải vào tệp trong khay để gửi.","Turn on to find iPhones previously paired with Roost on the local network. Open RoostPortal on the phone, then right-click a shelf file to send it."),
 Status::Loading=>l("Đang nạp thiết bị đã ghép…","Loading paired devices…"),
 Status::Denied=>l("Không đọc được thiết bị Portal trong Keychain.","Couldn't read the paired Portal devices from Keychain."),
 Status::Missing=>l("Chưa có iPhone được ghép với Roost. Ghép iPhone bằng Roost trước khi gửi.","No iPhone has been paired with Roost. Pair the iPhone in Roost before sending."),
 Status::Failed=>l("Không tìm được dịch vụ Bonjour.","Bonjour discovery is unavailable."),
 Status::Ready=>{let n=PHONES.with_borrow(Vec::len);l(&format!("iPhone đang trực tuyến: {n}. Mở RoostPortal rồi bấm chuột phải vào tệp trong khay."),&format!("Online iPhones: {n}. Open RoostPortal and right-click a file in the shelf to send it."))}
}
}
extern "C" fn settings(_: &Object, _: Sel, _: id) {
    unsafe {
        let old = enabled();
        let alert: id = msg_send![class!(NSAlert), new];
        let _: () =
            msg_send![alert,setMessageText:l("Portal · Gửi sang iPhone","Portal · Send to iPhone")];
        let _: () = msg_send![alert,setInformativeText:status()];
        let _: id = msg_send![alert,addButtonWithTitle:if old{l("Tắt Portal","Turn off Portal")}else{l("Bật Portal","Turn on Portal")}];
        let _: id = msg_send![alert,addButtonWithTitle:l("Đóng","Close")];
        let choice: isize = msg_send![alert, runModal];
        let _: () = msg_send![alert, release];
        if choice == FIRST_BUTTON {
            let _: () = msg_send![defaults(),setBool:if old{NO}else{YES} forKey:ns(PREF)];
            sync();
        }
    }
}
extern "C" fn send(_: &Object, _: Sel, item: id) {
    unsafe {
        if !enabled() {
            return;
        }
        let represented: id = msg_send![item, representedObject];
        if represented == nil {
            return;
        }
        let file: id = msg_send![represented,objectAtIndex:0usize];
        let phone_id = text(msg_send![represented,objectAtIndex:1usize]);
        let path = PathBuf::from(text(msg_send![file, path]));
        if !path.is_file() {
            return;
        }
        let phone = PHONES.with_borrow(|s| s.iter().find(|p| p.id == phone_id).cloned());
        let pair = PAIRS.with_borrow(|s| s.iter().find(|p| p.id == phone_id).cloned());
        let (Some(phone), Some(pair)) = (phone, pair) else {
            return;
        };
        flight::depart(file);
        let proc: id = msg_send![class!(NSProcessInfo), processInfo];
        let host = text(msg_send![proc, hostName]);
        let ext: id = msg_send![file, pathExtension];
        let t: id = msg_send![class!(UTType),typeWithFilenameExtension:ext];
        let mime = if t != nil {
            text(msg_send![t, preferredMIMEType])
        } else {
            String::new()
        };
        std::thread::spawn(move || {
            let result = transport::to_phone(
                &phone.name,
                &phone.domain,
                &pair.id,
                &pair.key,
                &path,
                &host,
                if mime.is_empty() { FORMAT } else { &mime },
            );
            main_queue(move || {
                let title = if result.is_ok() {
                    l("Đã gửi sang iPhone", "Sent to iPhone")
                } else {
                    l("Không gửi được tệp", "Couldn't send the file")
                };
                let detail = result.err().unwrap_or(phone.name);
                focus::show_alert(
                    title,
                    ns(&detail),
                    "iphone",
                    nil,
                    sel!(portalSettings:),
                    ALERT,
                );
            });
        });
    }
}
pub(crate) unsafe fn items(menu: id, url: id) {
    if !enabled() || !PathBuf::from(text(msg_send![url, path])).is_file() {
        return;
    }
    PHONES.with_borrow(|phones|for p in phones{
 let title=l(&format!("Gửi sang {}",p.name),&format!("Send to {}",p.name));let item:id=msg_send![menu,addItemWithTitle:title action:sel!(portalSend:) keyEquivalent:ns("")];let _:()=msg_send![item,setTarget:TARGET.get()];
 let object:id=msg_send![class!(NSMutableArray),arrayWithObject:url];let _:()=msg_send![object,addObject:ns(&p.id)];let _:()=msg_send![item,setRepresentedObject:object];
 });
}
pub(crate) unsafe fn menu(menu: id) {
    let it: id = msg_send![menu,addItemWithTitle:l("Portal · Gửi sang iPhone…","Portal · Send to iPhone…") action:sel!(portalSettings:) keyEquivalent:ns("")];
    let _: () = msg_send![it,setTarget:TARGET.get()];
}
pub(crate) unsafe fn start() {
    if TARGET.get() != nil {
        return;
    }
    let mut d = ClassDecl::new("RoostPortalOutbound", class!(NSObject)).unwrap();
    d.add_method(
        sel!(portalSettings:),
        settings as extern "C" fn(&Object, Sel, id),
    );
    d.add_method(sel!(portalSend:), send as extern "C" fn(&Object, Sel, id));
    let target: id = msg_send![d.register(), new];
    TARGET.set(target);
    sync();
}
