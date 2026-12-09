use super::{sync, wings};
use crate::gtk::*;
use std::{cell::Cell, ptr::null_mut};

pub(crate) const SETTING: &str = "Caps Lock indicator";
const FILE: &str = "notch/caps-lock-indicator";
const OFF: &str = "off";
const ON: &str = "on";
const DURATION_MS: UInt = 3200;
pub(super) const LABEL_ON: &str = "ON";
pub(super) const LABEL_OFF: &str = "OFF";
pub(super) const SYMBOL: &str = "⇪";

thread_local! {
    static LAST: Cell<bool> = const { Cell::new(false) };
    static SHOW: Cell<Option<bool>> = const { Cell::new(None) };
    static TIMER: Cell<UInt> = const { Cell::new(0) };
    static ENABLED: Cell<bool> = const { Cell::new(true) };
}

#[link(name = "gdk-3")]
extern "C" {
    fn gdk_keymap_get_default() -> Obj;
    fn gdk_keymap_get_caps_lock_state(keymap: Obj) -> Int;
}

pub(crate) fn enabled() -> bool {
    crate::shelf::state_file(FILE)
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map_or(true, |saved| saved.trim() != OFF)
}
pub(crate) unsafe fn set_enabled(on: bool) -> bool {
    if on == ENABLED.get() {
        return true;
    }
    if crate::opening::save_choice(FILE, if on { ON } else { OFF }) {
        ENABLED.set(on);
        if !on {
            TIMER.with(|source| crate::cancel(source));
            display(None);
        }
        true
    } else {
        false
    }
}
pub(super) fn peek() -> Option<bool> {
    SHOW.get()
}

unsafe fn display(value: Option<bool>) {
    if SHOW.replace(value) != value {
        if let Some(w) = wings() {
            sync(w);
            crate::resize_closed();
        }
    }
}
unsafe extern "C" fn expire(_: Obj) -> Int {
    TIMER.set(0);
    display(None);
    FALSE
}
unsafe extern "C" fn changed(keymap: Obj, _: Obj) {
    let on = gdk_keymap_get_caps_lock_state(keymap) != FALSE;
    if LAST.replace(on) != on && ENABLED.get() {
        TIMER.with(|source| crate::cancel(source));
        display(Some(on));
        TIMER.set(g_timeout_add(DURATION_MS, expire, null_mut()));
    }
}
pub(super) unsafe fn start() {
    ENABLED.set(enabled());
    let keymap = gdk_keymap_get_default();
    if !keymap.is_null() {
        LAST.set(gdk_keymap_get_caps_lock_state(keymap) != FALSE);
        signal!(keymap, "state-changed", changed);
    }
}
