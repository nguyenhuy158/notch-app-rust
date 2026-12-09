use crate::gtk::*;
use std::{ffi::CStr, ptr::null_mut};

const GRAPHEME: &[u8] = b"\\X\0";

#[repr(C)]
struct Attribute {
    class: Obj,
    start: UInt,
    end: UInt,
}
#[link(name = "pango-1.0")]
extern "C" {
    fn pango_attr_list_new() -> Obj;
    fn pango_attr_list_unref(list: Obj);
    fn pango_attr_foreground_alpha_new(alpha: u16) -> *mut Attribute;
    fn pango_attr_list_insert(list: Obj, attribute: *mut Attribute);
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_label_set_attributes(label: Obj, list: Obj);
    fn gtk_label_get_text(label: Obj) -> Str;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_regex_new(pattern: Str, compile: Int, matching: Int, error: *mut Obj) -> Obj;
    fn g_regex_unref(regex: Obj);
    fn g_regex_match(regex: Obj, string: Str, flags: Int, info: *mut Obj) -> Int;
    fn g_match_info_fetch_pos(info: Obj, index: Int, start: *mut Int, end: *mut Int) -> Int;
    fn g_match_info_next(info: Obj, error: *mut Obj) -> Int;
    fn g_match_info_free(info: Obj);
}

fn boundaries(text: &CStr) -> Vec<UInt> {
    let mut ends = vec![0];
    unsafe {
        let regex = g_regex_new(GRAPHEME.as_ptr().cast(), 0, 0, null_mut());
        if regex.is_null() {
            return ends;
        }
        let mut info = null_mut();
        let mut matched = g_regex_match(regex, text.as_ptr(), 0, &mut info);
        while matched != FALSE {
            let mut end = 0;
            if g_match_info_fetch_pos(info, 0, null_mut(), &mut end) == FALSE {
                break;
            }
            ends.push(end as UInt);
            matched = g_match_info_next(info, null_mut());
        }
        if !info.is_null() {
            g_match_info_free(info);
        }
        g_regex_unref(regex);
    }
    ends
}

pub(super) unsafe fn label_boundaries(label: Obj) -> Vec<UInt> {
    boundaries(CStr::from_ptr(gtk_label_get_text(label)))
}
pub(super) unsafe fn clear(label: Obj) {
    gtk_label_set_attributes(label, null_mut());
}
pub(super) unsafe fn paint(label: Obj, ends: &[UInt], lit: f64) {
    let attrs = pango_attr_list_new();
    super::timing::for_each_run(lit, ends.len() - 1, |a, b, opacity| {
        let attr = pango_attr_foreground_alpha_new((opacity * f64::from(u16::MAX)).round() as u16);
        (*attr).start = ends[a];
        (*attr).end = ends[b];
        pango_attr_list_insert(attrs, attr);
    });
    gtk_label_set_attributes(label, attrs);
    pango_attr_list_unref(attrs);
}

#[test]
fn combining_marks_and_joined_emoji_use_whole_graphemes() {
    assert_eq!(boundaries(&cs("a\u{301}👩‍🚀B")), [0, 3, 14, 15]);
}
