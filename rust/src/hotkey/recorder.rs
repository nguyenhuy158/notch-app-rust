use super::*;
use cocoa::base::{BOOL, NO, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize};
use objc::{
    declare::ClassDecl,
    runtime::{Class, Object, Sel},
};

const CLASS: &str = "RoostShortcutRecorder";
const MENU: &str = "shortcutPopup";
const ESC: u32 = 53;
const NS_SHIFT: usize = 1 << 17;
const NS_CONTROL: usize = 1 << 18;
const NS_OPTION: usize = 1 << 19;
const NS_COMMAND: usize = 1 << 20;
const WIDTH: f64 = 134.;
const GAP: f64 = 8.;
thread_local! {static ACTIVE:Cell<id>=const{Cell::new(nil)};}

fn modifiers(flags: usize) -> u32 {
    [
        (NS_SHIFT, SHIFT),
        (NS_CONTROL, CONTROL),
        (NS_OPTION, OPTION),
        (NS_COMMAND, COMMAND),
    ]
    .into_iter()
    .filter(|(ns, _)| flags & ns != 0)
    .map(|(_, carbon)| carbon)
    .fold(0, |a, b| a | b)
}
fn printable(raw: &str) -> Option<String> {
    let s = raw.to_uppercase();
    (!s.is_empty()
        && s.len() <= 64
        && !s
            .chars()
            .any(|c| c.is_control() || ('\u{f700}'..='\u{f8ff}').contains(&c)))
    .then_some(s)
}
unsafe fn name(c: &Chord) -> String {
    let vi = crate::language::is_vietnamese();
    let key = match c.code {
        SPACE => {
            if vi {
                "Phím cách"
            } else {
                "Space"
            }
        }
        48 => "Tab",
        36 => "↩",
        51 => "⌫",
        53 => "Esc",
        76 => "⌤",
        117 => "⌦",
        115 => "↖",
        119 => "↘",
        116 => "⇞",
        121 => "⇟",
        123 => "←",
        124 => "→",
        125 => "↓",
        126 => "↑",
        _ => &c.legend,
    };
    let mut s = String::new();
    for (flag, symbol) in [(CONTROL, "⌃"), (OPTION, "⌥"), (SHIFT, "⇧"), (COMMAND, "⌘")] {
        if c.mods & flag != 0 {
            s.push_str(symbol);
        }
    }
    s.push(' ');
    s.push_str(key);
    s
}
unsafe fn legend(event: id, code: u32) -> String {
    let raw: id = msg_send![event,charactersByApplyingModifiers:0usize];
    if raw != nil {
        let bytes: *const std::ffi::c_char = msg_send![raw, UTF8String];
        if !bytes.is_null() {
            let s = CStr::from_ptr(bytes).to_string_lossy();
            if let Some(text) = printable(&s) {
                return text;
            }
            if let Some(f) = s
                .chars()
                .next()
                .map(|c| c as u32)
                .filter(|c| (0xf704..=0xf726).contains(c))
            {
                return format!("F{}", f - 0xf704 + 1);
            }
        }
    }
    format!("Key {code}")
}
unsafe fn refresh(menu: id) {
    if let Some(chord) = saved_custom() {
        let label = name(&chord);
        let title = localized(&label, &label);
        let n: isize = msg_send![menu, numberOfItems];
        if n == CUSTOM as isize {
            let _: () = msg_send![menu,addItemWithTitle:title];
        } else {
            let item: id = msg_send![menu,itemAtIndex:CUSTOM as isize];
            let _: () = msg_send![item,setTitle:title];
        }
    }
    let _: () = msg_send![menu,selectItemAtIndex:current() as isize];
}
unsafe fn stop(button: id) {
    if ACTIVE.get() != button {
        return;
    }
    ACTIVE.set(nil);
    let _: () = msg_send![button,setTitle:localized("Ghi phím tắt…","Record shortcut…")];
}
pub(super) unsafe fn accept_existing() -> bool {
    let b = ACTIVE.get();
    if b == nil {
        return false;
    }
    let w: id = msg_send![b, window];
    let key: BOOL = msg_send![w, isKeyWindow];
    if key == NO {
        stop(b);
        return false;
    }
    let first: id = msg_send![w, firstResponder];
    if first != b {
        stop(b);
        return false;
    }
    stop(b);
    true
}
extern "C" fn record_click(this: &Object, _: Sel, _: id) {
    unsafe {
        let b = this as *const _ as id;
        if ACTIVE.get() == b {
            stop(b);
            return;
        }
        let w: id = msg_send![b, window];
        let accepts: BOOL = msg_send![w,makeFirstResponder:b];
        if accepts == NO {
            return;
        }
        ACTIVE.set(b);
        let _: () = msg_send![b,setTitle:localized("Nhấn tổ hợp…","Press shortcut…")];
    }
}
unsafe fn capture(button: id, event: id) -> BOOL {
    if ACTIVE.get() != button {
        return NO;
    }
    let code: u16 = msg_send![event, keyCode];
    let code = u32::from(code);
    let flags: usize = msg_send![event, modifierFlags];
    let mods = modifiers(flags);
    if code == ESC && mods == 0 {
        stop(button);
        return YES;
    }
    let repeat: BOOL = msg_send![event, isARepeat];
    if repeat == YES {
        return YES;
    }
    if mods == 0 || code > KEY_LIMIT {
        let _: () = msg_send![button,setTitle:localized("Thêm ⌃ ⌥ ⇧ ⌘","Add ⌃ ⌥ ⇧ ⌘")];
        return YES;
    }
    let chord = Chord {
        code,
        mods,
        legend: legend(event, code),
    };
    if record(chord) {
        stop(button);
        let popup: id = *(*button).get_ivar(MENU);
        refresh(popup);
    } else {
        let _: () = msg_send![button,setTitle:localized("Phím bận · Thử lại","In use · Try again")];
    }
    YES
}
extern "C" fn key(this: &Object, _: Sel, event: id) {
    unsafe {
        if capture(this as *const _ as id, event) == NO {
            let _: () = msg_send![super(this,class!(NSButton)),keyDown:event];
        }
    }
}
extern "C" fn equivalent(this: &Object, _: Sel, event: id) -> BOOL {
    unsafe {
        if capture(this as *const _ as id, event) == YES {
            YES
        } else {
            msg_send![super(this,class!(NSButton)),performKeyEquivalent:event]
        }
    }
}
extern "C" fn first(_: &Object, _: Sel) -> BOOL {
    YES
}
extern "C" fn resign(this: &Object, _: Sel) -> BOOL {
    unsafe {
        stop(this as *const _ as id);
        msg_send![super(this, class!(NSButton)), resignFirstResponder]
    }
}
extern "C" fn deactivated(this: &Object, _: Sel, notice: id) {
    unsafe {
        let w: id = msg_send![notice, object];
        let owner: id = msg_send![this, window];
        if w == owner {
            stop(this as *const _ as id);
        }
    }
}
pub unsafe fn install_recorder(root: id, popup: id, popup_x: f64, y: f64) {
    let cls = Class::get(CLASS).unwrap_or_else(|| {
        let mut c = ClassDecl::new(CLASS, class!(NSButton)).unwrap();
        c.add_ivar::<id>(MENU);
        c.add_method(
            sel!(beginCapture:),
            record_click as extern "C" fn(&Object, Sel, id),
        );
        c.add_method(sel!(keyDown:), key as extern "C" fn(&Object, Sel, id));
        c.add_method(
            sel!(performKeyEquivalent:),
            equivalent as extern "C" fn(&Object, Sel, id) -> BOOL,
        );
        c.add_method(
            sel!(acceptsFirstResponder),
            first as extern "C" fn(&Object, Sel) -> BOOL,
        );
        c.add_method(
            sel!(resignFirstResponder),
            resign as extern "C" fn(&Object, Sel) -> BOOL,
        );
        c.add_method(
            sel!(deactivated:),
            deactivated as extern "C" fn(&Object, Sel, id),
        );
        c.register()
    });
    let b: id = msg_send![cls, alloc];
    let b: id = msg_send![b,initWithFrame:NSRect::new(NSPoint::new(popup_x-WIDTH-GAP,y),NSSize::new(WIDTH,28.))];
    (*b).set_ivar(MENU, popup);
    let _: () = msg_send![b,setTitle:localized("Ghi phím tắt…","Record shortcut…")];
    let _: () = msg_send![b,setBezelStyle:1usize];
    let _: () = msg_send![b,setTarget:b];
    let _: () = msg_send![b,setAction:sel!(beginCapture:)];
    let _: () = msg_send![b,setToolTip:localized("Bấm rồi nhấn tổ hợp phím. Esc để hủy.","Click and press a key with modifiers. Esc cancels.")];
    let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
    let _: () = msg_send![center,addObserver:b selector:sel!(deactivated:) name:localized("NSWindowDidResignKeyNotification","NSWindowDidResignKeyNotification") object:nil];
    let _: () = msg_send![root,addSubview:b];
    let _: () = msg_send![b, release];
    refresh(popup);
}
