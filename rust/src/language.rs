use cocoa::base::{id, nil, BOOL, YES};
use cocoa::foundation::NSString;
use objc::{class, msg_send, sel, sel_impl};

const LANGUAGE: &str = "language";
pub(crate) const CHOICES: [(&str, &str, &str); 3] = [
    ("auto", "Tự động (theo hệ thống)", "Automatic (system)"),
    ("vi", "Tiếng Việt", "Tiếng Việt"),
    ("en", "English", "English"),
];
const AUTOMATIC: usize = 0;
const VIETNAMESE: usize = 1;

unsafe fn string(s: &str) -> id {
    let text = NSString::alloc(nil).init_str(s);
    msg_send![text, autorelease]
}
unsafe fn choice_in(defaults: id) -> usize {
    let saved: id = msg_send![defaults,stringForKey:string(LANGUAGE)];
    if saved == nil {
        return AUTOMATIC;
    }
    CHOICES
        .iter()
        .position(|(key, _, _)| {
            let matches: BOOL = msg_send![saved,isEqualToString:string(key)];
            matches == YES
        })
        .unwrap_or(AUTOMATIC)
}
pub(crate) unsafe fn choice() -> usize {
    choice_in(msg_send![class!(NSUserDefaults), standardUserDefaults])
}
unsafe fn save(defaults: id, index: usize) -> bool {
    let Some((key, _, _)) = CHOICES.get(index) else {
        return false;
    };
    if choice_in(defaults) == index {
        return false;
    }
    let _: () = msg_send![defaults,setObject:string(key) forKey:string(LANGUAGE)];
    true
}
pub(crate) unsafe fn choose(index: usize) -> bool {
    save(
        msg_send![class!(NSUserDefaults), standardUserDefaults],
        index,
    )
}
pub unsafe fn is_vietnamese() -> bool {
    match choice() {
        VIETNAMESE => true,
        AUTOMATIC => {
            let preferred: id = msg_send![class!(NSLocale), preferredLanguages];
            let language: id = msg_send![preferred, firstObject];
            language != nil && {
                let matches: BOOL = msg_send![language,hasPrefix:string(CHOICES[VIETNAMESE].0)];
                matches == YES
            }
        }
        _ => false,
    }
}
pub unsafe fn localized(vi: &str, en: &str) -> id {
    string(if is_vietnamese() { vi } else { en })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_values_follow_system_and_explicit_choices_persist() {
        use cocoa::foundation::NSAutoreleasePool;
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let uuid: id = msg_send![class!(NSUUID), UUID];
            let suite: id = msg_send![uuid, UUIDString];
            let make = || {
                let store: id = msg_send![class!(NSUserDefaults), alloc];
                let store: id = msg_send![store,initWithSuiteName:suite];
                store
            };
            let store = make();
            let _: () = msg_send![store,setObject:string("unsupported") forKey:string(LANGUAGE)];
            assert_eq!(choice_in(store), 0);
            assert!(save(store, 1));
            let reader = make();
            assert_eq!(choice_in(reader), 1);
            assert!(save(reader, 2));
            assert!(save(reader, 0));
            assert!(!save(reader, 99));
            let _: () = msg_send![store,removePersistentDomainForName:suite];
            let _: () = msg_send![reader, release];
            let _: () = msg_send![store, release];
            let _: () = msg_send![pool, drain];
        }
    }
}
