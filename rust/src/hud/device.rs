use super::*;
use std::ffi::CStr;
use std::sync::OnceLock;

const DISPLAY_FRAMEWORK: &CStr =
    c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";
const KEYBOARD_FRAMEWORK: &CStr =
    c"/System/Library/PrivateFrameworks/CoreBrightness.framework/CoreBrightness";
type GetBrightness = unsafe extern "C" fn(u32, *mut f32) -> i32;
type SetBrightness = unsafe extern "C" fn(u32, f32) -> i32;
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGDisplayIsBuiltin(display: u32) -> u32;
    fn CGDisplayIsActive(display: u32) -> u32;
}
pub(super) unsafe fn built_in(screen: id) -> bool {
    let n = display::minimal::number(screen);
    CGDisplayIsBuiltin(n) != 0 && CGDisplayIsActive(n) != 0
}
unsafe fn brightness() -> Option<(GetBrightness, SetBrightness)> {
    static FUNCTIONS: OnceLock<Option<(GetBrightness, SetBrightness)>> = OnceLock::new();
    *FUNCTIONS.get_or_init(|| {
        let h = libc::dlopen(DISPLAY_FRAMEWORK.as_ptr(), libc::RTLD_LAZY);
        if h.is_null() {
            return None;
        }
        let get = libc::dlsym(h, c"DisplayServicesGetBrightness".as_ptr());
        let set = libc::dlsym(h, c"DisplayServicesSetBrightness".as_ptr());
        if get.is_null() || set.is_null() {
            return None;
        }
        Some((
            std::mem::transmute::<*mut libc::c_void, GetBrightness>(get),
            std::mem::transmute::<*mut libc::c_void, SetBrightness>(set),
        ))
    })
}
unsafe fn keyboard() -> Option<(id, u64)> {
    thread_local! { static CLIENT:std::cell::OnceCell<id>=const{std::cell::OnceCell::new()}; }
    let c = CLIENT.with(|c| {
        *c.get_or_init(|| {
            if libc::dlopen(KEYBOARD_FRAMEWORK.as_ptr(), libc::RTLD_LAZY).is_null() {
                return nil;
            }
            Class::get("KeyboardBrightnessClient").map_or(nil, |cls| msg_send![cls, new])
        })
    });
    if c == nil {
        return None;
    }
    for s in [
        sel!(copyKeyboardBacklightIDs),
        sel!(brightnessForKeyboard:),
        sel!(setBrightness:forKeyboard:),
    ] {
        let ok: BOOL = msg_send![c,respondsToSelector:s];
        if ok != YES {
            return None;
        }
    }
    let ids: id = msg_send![c, copyKeyboardBacklightIDs];
    let first: id = msg_send![ids, firstObject];
    let n = (first != nil).then(|| msg_send![first, unsignedLongLongValue]);
    let _: () = msg_send![ids, release];
    n.map(|n| (c, n))
}
pub(super) unsafe fn change(kind: Kind, screen: id, key: u16, fine: bool) -> Option<Level> {
    let initial = |gain: f64, muted: bool| Level { kind, gain, muted };
    match kind {
        Kind::Volume => {
            let (dev, gain, muted) = sound::output_state();
            let old = initial(f64::from(gain?), muted);
            let new = old.adjust(key, fine);
            if old.gain != new.gain && !sound::set_output_volume(dev, new.gain as f32) {
                return None;
            }
            if old.muted != new.muted && !sound::set_output_mute(dev, new.muted) {
                if old.gain == new.gain {
                    return None;
                }
                return Some(Level { muted, ..new });
            }
            Some(new)
        }
        Kind::Display => {
            let pointer: NSPoint = msg_send![class!(NSEvent), mouseLocation];
            if !built_in(screen) || !display::contains(screen.frame(), pointer) {
                return None;
            }
            let n = display::minimal::number(screen);
            let (get, set) = brightness()?;
            let mut gain = 0.;
            if get(n, &mut gain) != 0 || !gain.is_finite() {
                return None;
            }
            let new = initial(f64::from(gain), false).adjust(key, fine);
            (set(n, new.gain as f32) == 0).then_some(new)
        }
        Kind::Keyboard => {
            let (client, n) = keyboard()?;
            let gain: f32 = msg_send![client,brightnessForKeyboard:n];
            if !gain.is_finite() {
                return None;
            }
            let new = initial(f64::from(gain), false).adjust(key, fine);
            let ok: BOOL = msg_send![client,setBrightness:new.gain as f32 forKeyboard:n];
            (ok == YES).then_some(new)
        }
    }
}
