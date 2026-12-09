#[path = "../../shared/premium.rs"]
mod verification;
use crate::language::localized;
use cocoa::base::{id, nil, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::{cell::RefCell, ffi::CStr};

const TITLE: &str = "Roost Premium";
const ITEM: &str = "Roost Premium…";
const KEY: &str = "premium.key";
const OLD_FLAG: &str = "premium.unlocked";
const FIELD_WIDTH: f64 = 330.;
const FIELD_HEIGHT: f64 = 24.;
const FIRST_BUTTON: isize = 1000;
const PREVIEW: &str = "ROOST-…";
thread_local! {static OWNER:RefCell<Option<String>>=const{RefCell::new(None)};}
unsafe fn ns(value: &str) -> id {
    let s = NSString::alloc(nil).init_str(value);
    msg_send![s, autorelease]
}
unsafe fn copied(s: id) -> Option<String> {
    if s == nil {
        return None;
    }
    let ptr: *const std::ffi::c_char = msg_send![s, UTF8String];
    (!ptr.is_null()).then(|| CStr::from_ptr(ptr).to_string_lossy().into_owned())
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
pub unsafe fn start() {
    let d = defaults();
    let _: () = msg_send![d,removeObjectForKey:ns(OLD_FLAG)];
    let saved: id = msg_send![d,stringForKey:ns(KEY)];
    OWNER.replace(copied(saved).as_deref().and_then(verification::owner));
}
unsafe fn alert(message: id) -> id {
    let a: id = msg_send![class!(NSAlert), new];
    let _: () = msg_send![a,setMessageText:ns(TITLE)];
    let _: () = msg_send![a,setInformativeText:message];
    a
}
unsafe fn activated(owner: &str) {
    let title = localized(
        &format!("Khóa tặng cho {owner}."),
        &format!("Gift key for {owner}."),
    );
    let a = alert(title);
    let _: id = msg_send![a,addButtonWithTitle:localized("Đóng","Close")];
    let _: id = msg_send![a,addButtonWithTitle:localized("Gỡ khóa","Remove key")];
    let response: isize = msg_send![a, runModal];
    let _: () = msg_send![a, release];
    if response == FIRST_BUTTON + 1 {
        let _: () = msg_send![defaults(),removeObjectForKey:ns(KEY)];
        OWNER.replace(None);
    }
}
extern "C" fn show(_: &Class, _: Sel, _: id) {
    unsafe {
        let app: id = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![app,activateIgnoringOtherApps:YES];
        if let Some(owner) = OWNER.with_borrow(Clone::clone) {
            activated(&owner);
            return;
        }
        let initial = localized(
            "Nhập khóa quà tặng để xác minh ngay trên máy. Mọi tính năng đều miễn phí.",
            "Enter a gift key to verify it on this Mac. All features are free.",
        );
        let a = alert(initial);
        let field: id = msg_send![class!(NSSecureTextField), alloc];
        let field: id = msg_send![field,initWithFrame:NSRect::new(NSPoint::new(0.,0.),NSSize::new(FIELD_WIDTH,FIELD_HEIGHT))];
        let _: () = msg_send![field,setPlaceholderString:ns(PREVIEW)];
        let _: () = msg_send![field,setAccessibilityLabel:localized("Khóa quà tặng","Gift key")];
        let _: () = msg_send![a,setAccessoryView:field];
        let _: id = msg_send![a,addButtonWithTitle:localized("Kích hoạt","Activate")];
        let _: id = msg_send![a,addButtonWithTitle:localized("Hủy","Cancel")];
        let w: id = msg_send![a, window];
        let _: () = msg_send![w,setInitialFirstResponder:field];
        loop {
            let response: isize = msg_send![a, runModal];
            if response != FIRST_BUTTON {
                break;
            }
            let v: id = msg_send![field, stringValue];
            let key = copied(v).unwrap_or_default();
            if let Some(owner) = verification::owner(&key) {
                let _: () = msg_send![defaults(),setObject:ns(key.trim()) forKey:ns(KEY)];
                OWNER.replace(Some(owner.clone()));
                activated(&owner);
                break;
            }
            let _: () = msg_send![a,setInformativeText:localized("Khóa không hợp lệ. Kiểm tra và thử lại.","Invalid gift key. Check the key and try again.")];
            let _: () = msg_send![field,selectText:nil];
        }
        let _: () = msg_send![field, release];
        let _: () = msg_send![a, release];
    }
}
pub unsafe fn add_menu_item(menu: id) {
    const CLASS: &str = "NotchPremiumActions";
    let target = Class::get(CLASS).unwrap_or_else(|| {
        let mut c = ClassDecl::new(CLASS, class!(NSObject)).unwrap();
        c.add_class_method(sel!(premiumKey:), show as extern "C" fn(&Class, Sel, id));
        c.register()
    });
    let item: id =
        msg_send![menu,addItemWithTitle:ns(ITEM) action:sel!(premiumKey:) keyEquivalent:ns("")];
    let _: () = msg_send![item,setTarget:target];
    let img: id = msg_send![class!(NSImage),imageWithSystemSymbolName:ns("gift") accessibilityDescription:nil];
    let _: () = msg_send![item,setImage:img];
}
