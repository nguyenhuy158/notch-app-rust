use super::{sync, wings};
use crate::gtk::*;
use std::{cell::Cell, ffi::CStr, ptr::null_mut};
mod x11;
pub(crate) const SETTING: &str = "Vietnamese input indicator";
const FILE: &str = "notch/input-source-indicator";
const ON: &str = "on";
const OFF: &str = "off";
const SCHEMA: &str = "org.gnome.desktop.input-sources";
const MRU: &str = "mru-sources";
const SOURCES: &str = "sources";
const CURRENT: &str = "current";
const DEBOUNCE: UInt = 300;
const DURATION: UInt = 2000;
pub(super) const VI: &str = "V";
pub(super) const EN: &str = "E";
pub(super) const SYMBOL: &str = "⌨";
thread_local! {
 static SETTINGS:Cell<Obj>=const{Cell::new(null_mut())};
 static SHELL:Cell<Option<bool>>=const{Cell::new(None)};
 static LAST:Cell<Option<bool>>=const{Cell::new(None)};
 static SHOWN:Cell<Option<bool>>=const{Cell::new(None)};
 static DEFER:Cell<UInt>=const{Cell::new(0)};
 static TIMER:Cell<UInt>=const{Cell::new(0)};
 static ENABLED:Cell<bool>=const{Cell::new(true)};
}
extern "C" {
    fn g_settings_schema_source_get_default() -> Obj;
    fn g_settings_schema_source_lookup(s: Obj, key: Str, recurse: Int) -> Obj;
    fn g_settings_schema_unref(s: Obj);
    fn g_settings_new(name: Str) -> Obj;
    fn g_settings_get_value(s: Obj, k: Str) -> Obj;
    fn g_settings_get_uint(s: Obj, k: Str) -> UInt;
    fn g_variant_n_children(v: Obj) -> usize;
    fn g_variant_get_child_value(v: Obj, index: usize) -> Obj;
    fn g_variant_get_string(v: Obj, len: *mut usize) -> Str;
    fn g_variant_unref(v: Obj);
}
pub(crate) fn enabled() -> bool {
    crate::shelf::state_file(FILE)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or(true, |s| s.trim() != OFF)
}
pub(crate) unsafe fn set_enabled(on: bool) -> bool {
    if !crate::opening::save_choice(FILE, if on { ON } else { OFF }) {
        return false;
    }
    ENABLED.set(on);
    if !on {
        TIMER.with(|s| crate::cancel(s));
        display(None);
    }
    true
}
pub(super) fn peek() -> Option<bool> {
    SHOWN.get()
}
fn vietnamese(id: &str) -> bool {
    let normalized = id.to_ascii_lowercase();
    let parts = normalized.split([':', '+', '_', '-']).collect::<Vec<_>>();
    matches!(
        parts.first(),
        Some(
            &"vn"
                | &"vi"
                | &"unikey"
                | &"bamboo"
                | &"ibusbamboo"
                | &"vietnamese"
                | &"telex"
                | &"vni"
        )
    ) || (parts.first() == Some(&"xkb") && parts.get(1).is_some_and(|p| *p == "vn" || *p == "vi"))
}
unsafe fn selected(settings: Obj, key: &str, index: usize) -> Option<bool> {
    let values = g_settings_get_value(settings, cs(key).as_ptr());
    if values.is_null() {
        return None;
    }
    let source = if index < g_variant_n_children(values) {
        let item = g_variant_get_child_value(values, index);
        let id = g_variant_get_child_value(item, 1);
        let selected = CStr::from_ptr(g_variant_get_string(id, null_mut()))
            .to_str()
            .ok()
            .filter(|s| !s.is_empty())
            .map(vietnamese);
        g_variant_unref(id);
        g_variant_unref(item);
        selected
    } else {
        None
    };
    g_variant_unref(values);
    source
}
unsafe fn current() -> Option<bool> {
    if let Some(v) = SHELL.get() {
        return Some(v);
    }
    let s = SETTINGS.get();
    if !s.is_null() {
        if let Some(user) = selected(s, MRU, 0) {
            return Some(user);
        }
    }
    x11::layout().or_else(|| {
        if s.is_null() {
            None
        } else {
            selected(
                s,
                SOURCES,
                g_settings_get_uint(s, cs(CURRENT).as_ptr()) as usize,
            )
        }
    })
}
unsafe fn display(v: Option<bool>) {
    if SHOWN.replace(v) != v {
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
unsafe extern "C" fn settle(_: Obj) -> Int {
    DEFER.set(0);
    let Some(next) = current() else { return FALSE };
    let old = LAST.replace(Some(next));
    if old.is_some_and(|v| v != next) && ENABLED.get() {
        display(Some(next));
        TIMER.with(|s| crate::cancel(s));
        TIMER.set(g_timeout_add(DURATION, expire, null_mut()));
    }
    FALSE
}
unsafe fn schedule() {
    DEFER.with(|s| crate::cancel(s));
    DEFER.set(g_timeout_add(DEBOUNCE, settle, null_mut()));
}
unsafe extern "C" fn setting(_: Obj, _: Str, _: Obj) {
    schedule();
}
pub(super) unsafe fn start() {
    ENABLED.set(enabled());
    let source = g_settings_schema_source_get_default();
    if !source.is_null() {
        let schema = g_settings_schema_source_lookup(source, cs(SCHEMA).as_ptr(), TRUE);
        if !schema.is_null() {
            g_settings_schema_unref(schema);
            let s = g_settings_new(cs(SCHEMA).as_ptr());
            SETTINGS.set(s);
            for key in [MRU, SOURCES, CURRENT] {
                crate::gtk::bind(
                    s,
                    &format!("changed::{key}"),
                    std::mem::transmute::<unsafe extern "C" fn(Obj, Str, Obj), Callback>(setting),
                );
            }
        }
    }
    x11::start();
    LAST.set(current());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_layouts_and_input_engines() {
        for id in ["vn", "vn+us", "bamboo", "Unikey", "xkb:vn::vie"] {
            assert!(vietnamese(id));
        }
        assert!(!vietnamese("BambooUs"));
        assert!(!vietnamese("us+intl"));
    }
}

const SOURCE_ACTION: &str = "input-source-selected";
const SOURCE_TYPE: &[u8] = b"(bs)\0";
extern "C" {
    fn g_variant_get_boolean(v: Obj) -> Int;
}
unsafe extern "C" fn shell(_: Obj, param: Obj, _: Obj) {
    if param.is_null() {
        return;
    }
    let first = g_variant_get_child_value(param, 0);
    let name = g_variant_get_child_value(param, 1);
    let baseline = g_variant_get_boolean(first) != FALSE;
    let state = CStr::from_ptr(g_variant_get_string(name, null_mut()))
        .to_str()
        .ok()
        .filter(|s| !s.is_empty())
        .map(vietnamese);
    g_variant_unref(name);
    g_variant_unref(first);
    if let Some(v) = state {
        SHELL.set(Some(v));
        if baseline {
            LAST.set(Some(v));
        } else {
            schedule();
        }
    } else if baseline {
        SHELL.set(None);
        LAST.set(current());
    }
}
pub(crate) unsafe fn register(app: Obj) {
    let action = g_simple_action_new(cs(SOURCE_ACTION).as_ptr(), SOURCE_TYPE.as_ptr());
    signal!(action, "activate", shell);
    g_action_map_add_action(app, action);
    g_object_unref(action);
}
