mod recorder;
use crate::language::localized;
use cocoa::base::{id, nil};
use objc::{class, msg_send, sel, sel_impl};
pub use recorder::install_recorder;
use std::{
    cell::{Cell, RefCell},
    ffi::{c_void, CStr},
    ptr,
};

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
const PROJECTS: u32 = 2;
const P: u32 = 35;
const OPTION: u32 = 1 << 11;
const CONTROL: u32 = 1 << 12;
const SPACE: u32 = 49;
const N: u32 = 45;
const M: u32 = 46;
const PREF: &str = "hotkey";
const LAST_CUSTOM: &str = "recordedToggleShortcut";
const CUSTOM_KEY: &str = "custom";
const CUSTOM: usize = CHOICES.len();
const COMMAND: u32 = 1 << 8;
const SHIFT: u32 = 1 << 9;
const ALLOWED: u32 = COMMAND | OPTION | CONTROL | SHIFT;
const EXCLUSIVE: u32 = 1;
const KEY_LIMIT: u32 = 127;
#[derive(Clone, Debug, PartialEq)]
struct Chord {
    code: u32,
    mods: u32,
    legend: String,
}
impl Chord {
    fn read(value: &str) -> Option<Self> {
        let mut parts = value.splitn(3, '/');
        let code = parts.next()?.parse().ok()?;
        let mods = parts.next()?.parse().ok()?;
        let legend = parts.next()?.to_owned();
        if code > KEY_LIMIT
            || mods == 0
            || mods & !ALLOWED != 0
            || legend.is_empty()
            || legend.len() > 64
            || legend.chars().any(char::is_control)
        {
            return None;
        }
        Some(Self { code, mods, legend })
    }
    fn storage(&self) -> String {
        format!("{}/{}/{}", self.code, self.mods, self.legend)
    }
}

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
    static CUSTOM_CHORD:RefCell<Option<Chord>>=const{RefCell::new(None)};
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
            || !matches!(key.id, TOGGLE | PROJECTS)
        {
            return NOT_HANDLED;
        }
        if key.id == PROJECTS {
            crate::projects::toggle();
            return OK;
        }
        if recorder::accept_existing() {
            return OK;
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
                if crate::display::contains(rect, mouse) {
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
fn saved_custom() -> Option<Chord> {
    CUSTOM_CHORD.with_borrow(Clone::clone)
}
fn selected_binding() -> Option<(u32, u32)> {
    if current() == CUSTOM {
        saved_custom().map(|c| (c.code, c.mods))
    } else {
        binding(current())
    }
}
unsafe fn apply(index: usize, next_binding: Option<(u32, u32)>) -> Result<(), Status> {
    if selected_binding() == next_binding {
        CURRENT.set(index);
        return Ok(());
    }
    let mut next = ptr::null_mut();
    if let Some((code, modifiers)) = next_binding {
        if !HANDLER_READY.get() {
            return Err(NOT_HANDLED);
        }
        let rc = RegisterEventHotKey(
            code,
            modifiers,
            KeyId {
                signature: SIGNATURE,
                id: TOGGLE,
            },
            GetApplicationEventTarget(),
            EXCLUSIVE,
            &mut next,
        );
        if rc != OK {
            return Err(rc);
        }
    }
    let old = REGISTERED.get();
    if !old.is_null() {
        let rc = UnregisterEventHotKey(old);
        if rc != OK {
            if !next.is_null() {
                UnregisterEventHotKey(next);
            }
            return Err(rc);
        }
    }
    REGISTERED.set(next);
    CURRENT.set(index);
    Ok(())
}
unsafe fn write(key: &str, value: &str) {
    let _: () = msg_send![defaults(),setObject:localized(value,value) forKey:localized(key,key)];
}
unsafe fn preference(key: &str) -> Option<String> {
    let raw: id = msg_send![defaults(),stringForKey:localized(key,key)];
    if raw == nil {
        return None;
    }
    let bytes: *const std::ffi::c_char = msg_send![raw, UTF8String];
    (!bytes.is_null()).then(|| CStr::from_ptr(bytes).to_string_lossy().into_owned())
}
unsafe fn record(chord: Chord) -> bool {
    if !install_record(&chord, |binding| apply(CUSTOM, Some(binding)).is_ok()) {
        return false;
    }
    write(LAST_CUSTOM, &chord.storage());
    write(PREF, CUSTOM_KEY);
    true
}
fn install_record(chord: &Chord, register: impl FnOnce((u32, u32)) -> bool) -> bool {
    if !register((chord.code, chord.mods)) {
        return false;
    }
    CUSTOM_CHORD.replace(Some(chord.clone()));
    true
}
pub unsafe fn choose(index: usize) -> bool {
    if index == CUSTOM {
        return saved_custom().is_some_and(|c| record(c));
    }
    let Some((key, _)) = CHOICES.get(index) else {
        return false;
    };
    if apply(index, binding(index)).is_err() {
        return false;
    }
    write(PREF, key);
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
    let custom = preference(LAST_CUSTOM).and_then(|s| Chord::read(&s));
    CUSTOM_CHORD.replace(custom.clone());
    let value = preference(PREF);
    let index = match value.as_deref() {
        Some(CUSTOM_KEY) if custom.is_some() => CUSTOM,
        value => CHOICES
            .iter()
            .position(|(key, _)| Some(*key) == value)
            .unwrap_or(DEFAULT),
    };
    let selected = if index == CUSTOM {
        custom.map(|c| (c.code, c.mods))
    } else {
        binding(index)
    };
    if let Err(status) = apply(index, selected) {
        eprintln!("Could not register notch shortcut ({status})");
    }
    if status == OK {
        let mut reg = ptr::null_mut();
        let status = RegisterEventHotKey(
            P,
            CONTROL | OPTION,
            KeyId {
                signature: SIGNATURE,
                id: PROJECTS,
            },
            GetApplicationEventTarget(),
            EXCLUSIVE,
            &mut reg,
        );
        if status != OK {
            eprintln!("Could not register project workspace shortcut ({status})");
        }
    }
}
#[cfg(test)]
mod custom_tests {
    use super::*;
    #[test]
    fn bindings_validate_and_round_trip() {
        let c = Chord {
            code: 45,
            mods: CONTROL | SHIFT,
            legend: "N".into(),
        };
        assert_eq!(Chord::read(&c.storage()), Some(c));
        assert!(Chord::read("128/2048/X").is_none());
        assert!(Chord::read("4/0/X").is_none());
        assert!(Chord::read("4/4/X").is_none());
        assert!(Chord::read("4/2048/").is_none());
        assert_eq!(Chord::read("44/2048//").unwrap().legend, "/");
    }
    #[test]
    fn rejected_replacement_keeps_last_accepted_chord() {
        let old = Chord {
            code: 6,
            mods: OPTION,
            legend: "Z".into(),
        };
        let new = Chord {
            code: 8,
            mods: CONTROL,
            legend: "C".into(),
        };
        assert!(install_record(&old, |_| true));
        assert!(!install_record(&new, |_| false));
        assert_eq!(saved_custom(), Some(old));
        assert!(install_record(&new, |_| true));
        assert_eq!(saved_custom(), Some(new));
    }
}
