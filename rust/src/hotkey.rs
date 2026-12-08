use crate::language::localized;
use cocoa::base::{id, nil};
use objc::{class, msg_send, sel, sel_impl};
use std::{cell::Cell, ffi::c_void, ptr};

type Ref = *mut c_void;
type Status = i32;
const OK: Status = 0;
const NOT_HANDLED: Status = -9874;
const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const HOTKEY_PRESSED: u32 = 5;
const DIRECT: u32 = u32::from_be_bytes(*b"----");
const HOTKEY_ID: u32 = u32::from_be_bytes(*b"hkid");
const SIGNATURE: u32 = u32::from_be_bytes(*b"NTCH");
const TOGGLE: u32 = 1;
const OPTION: u32 = 1 << 11;
const CONTROL: u32 = 1 << 12;
const SPACE: u32 = 49;
const N: u32 = 45;
const M: u32 = 46;
const PREF: &str = "hotkey";
pub const CHOICES: [(&str, &str); 4] = [
    ("off", "Off"),
    ("optionSpace", "⌥ Space"),
    ("ctrlOptionN", "⌃ ⌥ N"),
    ("ctrlOptionM", "⌃ ⌥ M"),
];
const DEFAULT: usize = 1;

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}
#[repr(C)]
#[derive(Default)]
struct KeyId {
    signature: u32,
    id: u32,
}
#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetApplicationEventTarget() -> Ref;
    fn InstallEventHandler(
        target: Ref,
        handler: extern "C" fn(Ref, Ref, Ref) -> Status,
        count: u32,
        kinds: *const EventType,
        context: Ref,
        result: *mut Ref,
    ) -> Status;
    fn RegisterEventHotKey(
        code: u32,
        modifiers: u32,
        key: KeyId,
        target: Ref,
        options: u32,
        result: *mut Ref,
    ) -> Status;
    fn UnregisterEventHotKey(key: Ref) -> Status;
    fn GetEventParameter(
        event: Ref,
        name: u32,
        typ: u32,
        actual: *mut u32,
        size: u32,
        used: *mut u32,
        out: *mut KeyId,
    ) -> Status;
}
thread_local! {
    static REGISTERED:Cell<Ref>=const {Cell::new(ptr::null_mut())};
    static CURRENT:Cell<usize>=const {Cell::new(0)};
    static HANDLER_READY:Cell<bool>=const {Cell::new(false)};
    pub static PINNED:Cell<bool>=const {Cell::new(false)};
}
extern "C" fn pressed(_: Ref, event: Ref, context: Ref) -> Status {
    unsafe {
        let mut key = KeyId::default();
        if GetEventParameter(
            event,
            DIRECT,
            HOTKEY_ID,
            ptr::null_mut(),
            size_of::<KeyId>() as u32,
            ptr::null_mut(),
            &mut key,
        ) != OK
            || key.signature != SIGNATURE
            || key.id != TOGGLE
        {
            return NOT_HANDLED;
        }
        let view = context as id;
        let open = crate::tabs::is_collapsed();
        PINNED.set(open);
        let panel: id = msg_send![view, window];
        let mut screen: id = msg_send![panel, screen];
        if open {
            let screens: id = msg_send![class!(NSScreen), screens];
            let mouse: cocoa::foundation::NSPoint = msg_send![class!(NSEvent), mouseLocation];
            let count: usize = msg_send![screens, count];
            for i in 0..count {
                let candidate: id = msg_send![screens,objectAtIndex:i];
                let rect: cocoa::foundation::NSRect = msg_send![candidate, frame];
                if (rect.origin.x..rect.origin.x + rect.size.width).contains(&mouse.x)
                    && (rect.origin.y..rect.origin.y + rect.size.height).contains(&mouse.y)
                {
                    screen = candidate;
                    break;
                }
            }
        }
        crate::resize_on(&*view, open, screen);
        OK
    }
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
pub fn current() -> usize {
    CURRENT.get()
}
fn binding(index: usize) -> Option<(u32, u32)> {
    match index {
        1 => Some((SPACE, OPTION)),
        2 => Some((N, CONTROL | OPTION)),
        3 => Some((M, CONTROL | OPTION)),
        _ => None,
    }
}
unsafe fn apply(index: usize) -> Result<(), Status> {
    if current() == index {
        return Ok(());
    }
    let mut next = ptr::null_mut();
    if let Some((code, modifiers)) = binding(index) {
        if !HANDLER_READY.get() {
            return Err(NOT_HANDLED);
        }
        let status = RegisterEventHotKey(
            code,
            modifiers,
            KeyId {
                signature: SIGNATURE,
                id: TOGGLE,
            },
            GetApplicationEventTarget(),
            0,
            &mut next,
        );
        if status != OK {
            return Err(status);
        }
    }
    let old = REGISTERED.get();
    if !old.is_null() {
        let status = UnregisterEventHotKey(old);
        if status != OK {
            if !next.is_null() {
                UnregisterEventHotKey(next);
            }
            return Err(status);
        }
    }
    REGISTERED.set(next);
    CURRENT.set(index);
    Ok(())
}
pub unsafe fn choose(index: usize) -> bool {
    let Some((key, _)) = CHOICES.get(index) else {
        return false;
    };
    if apply(index).is_err() {
        return false;
    }
    let _: () = msg_send![defaults(),setObject:localized(key,key) forKey:localized(PREF,PREF)];
    true
}
pub unsafe fn start(view: id) {
    let status = InstallEventHandler(
        GetApplicationEventTarget(),
        pressed,
        1,
        &EventType {
            class: KEYBOARD,
            kind: HOTKEY_PRESSED,
        },
        view.cast(),
        ptr::null_mut(),
    );
    HANDLER_READY.set(status == OK);
    let value: id = msg_send![defaults(),stringForKey:localized(PREF,PREF)];
    let index = if value == nil {
        DEFAULT
    } else {
        CHOICES
            .iter()
            .position(|(key, _)| {
                let eq: cocoa::base::BOOL = msg_send![value,isEqualToString:localized(key,key)];
                eq == cocoa::base::YES
            })
            .unwrap_or(DEFAULT)
    };
    if let Err(status) = apply(index) {
        eprintln!("Could not register notch shortcut ({status})");
    }
}
