use cocoa::base::{id, nil, BOOL, NO, YES};
use cocoa::foundation::NSString;
use objc::{class, msg_send, sel, sel_impl};

unsafe fn string(s: &str) -> id {
    let text = NSString::alloc(nil).init_str(s);
    msg_send![text, autorelease]
}
pub unsafe fn is_vietnamese() -> bool {
    const LANGUAGE: &str = "language";
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let setting: id = msg_send![defaults,stringForKey:string(LANGUAGE)];
    let language = if setting != nil && {
        let automatic: BOOL = msg_send![setting,isEqualToString:string("auto")];
        automatic == NO
    } {
        setting
    } else {
        let preferred: id = msg_send![class!(NSLocale), preferredLanguages];
        msg_send![preferred, firstObject]
    };
    language != nil && {
        let matches: BOOL = msg_send![language,hasPrefix:string("vi")];
        matches == YES
    }
}
pub unsafe fn localized(vi: &str, en: &str) -> id {
    string(if is_vietnamese() { vi } else { en })
}
