use super::*;
use block::{Block, ConcreteBlock};
use std::ffi::{c_char, c_void, CStr};
use std::ptr::null;
type Obj = *mut c_void;
type Changed = Block<(Obj, Obj, bool), ()>;
type ReadKey = Block<(*const c_char, i32, *const u8, usize), bool>;
type Config = Block<(Obj,), ()>;
const SERVICE: &[u8] = b"_roost-iphone._tcp\0";
const DEVICE: &[u8] = b"device\0";
#[link(name = "Network", kind = "framework")]
#[allow(improper_ctypes)]
extern "C" {
    static _dispatch_main_q: u8;
    static _nw_parameters_configure_protocol_disable: *const Config;
    static _nw_parameters_configure_protocol_default_configuration: *const Config;
    fn nw_parameters_create_secure_tcp(tls: *const Config, tcp: *const Config) -> Obj;
    fn nw_parameters_set_include_peer_to_peer(p: Obj, on: bool);
    fn nw_browse_descriptor_create_bonjour_service(
        kind: *const c_char,
        domain: *const c_char,
    ) -> Obj;
    fn nw_browse_descriptor_set_include_txt_record(d: Obj, on: bool);
    fn nw_browser_create(d: Obj, p: Obj) -> Obj;
    fn nw_browser_set_queue(b: Obj, q: *const u8);
    fn nw_browser_set_browse_results_changed_handler(b: Obj, change: &Changed);
    fn nw_browser_start(b: Obj);
    fn nw_browser_cancel(b: Obj);
    fn nw_browse_result_copy_endpoint(r: Obj) -> Obj;
    fn nw_browse_result_copy_txt_record_object(r: Obj) -> Obj;
    fn nw_endpoint_get_bonjour_service_name(e: Obj) -> *const c_char;
    fn nw_endpoint_get_bonjour_service_domain(e: Obj) -> *const c_char;
    fn nw_txt_record_access_key(t: Obj, k: *const c_char, reader: &ReadKey) -> bool;
    fn nw_release(o: Obj);
}
unsafe fn part(v: *const c_char) -> Option<String> {
    if v.is_null() {
        None
    } else {
        CStr::from_ptr(v).to_str().ok().map(str::to_owned)
    }
}
unsafe fn phone(r: Obj) -> Option<Phone> {
    if r.is_null() {
        return None;
    }
    let e = nw_browse_result_copy_endpoint(r);
    if e.is_null() {
        return None;
    }
    let name = part(nw_endpoint_get_bonjour_service_name(e));
    let domain = part(nw_endpoint_get_bonjour_service_domain(e));
    nw_release(e);
    let t = nw_browse_result_copy_txt_record_object(r);
    if t.is_null() {
        return None;
    }
    let token = std::cell::RefCell::new(None);
    let cell = &token;
    let read = ConcreteBlock::new(
        move |_: *const c_char, _found: i32, value: *const u8, n: usize| {
            if !value.is_null() && n > 0 {
                *cell.borrow_mut() = std::str::from_utf8(std::slice::from_raw_parts(value, n))
                    .ok()
                    .map(str::to_owned);
            }
            true
        },
    );
    nw_txt_record_access_key(t, DEVICE.as_ptr().cast(), &read);
    nw_release(t);
    Some(Phone {
        name: name?,
        domain: domain?,
        id: token.into_inner()?,
    })
}
pub(super) unsafe fn begin(generation: usize) -> Obj {
    let p = nw_parameters_create_secure_tcp(
        _nw_parameters_configure_protocol_disable,
        _nw_parameters_configure_protocol_default_configuration,
    );
    nw_parameters_set_include_peer_to_peer(p, true);
    let d = nw_browse_descriptor_create_bonjour_service(SERVICE.as_ptr().cast(), null());
    nw_browse_descriptor_set_include_txt_record(d, true);
    let browser = nw_browser_create(d, p);
    nw_release(d);
    nw_release(p);
    if browser.is_null() {
        return browser;
    }
    let handler = ConcreteBlock::new(move |old: Obj, new: Obj, complete: bool| {
        if GENERATION.get() != generation {
            return;
        }
        let old = phone(old);
        let new = phone(new);
        change(old, new);
        if complete {
            crate::tabs::refresh_visible_shelf();
        }
    })
    .copy();
    nw_browser_set_queue(browser, &raw const _dispatch_main_q);
    nw_browser_set_browse_results_changed_handler(browser, &handler);
    nw_browser_start(browser);
    browser
}
pub(super) unsafe fn stop(b: Obj) {
    if !b.is_null() {
        nw_browser_cancel(b);
        nw_release(b);
    }
}
