use crate::gtk::*;
use std::{ffi::CStr, process::Command, ptr::null_mut};

const ACTION: &str = "push";
const OBJECT_PATH: &str = "/io/github/nguyenhuy158/Notch";
const ACTIVATE_METHOD: &str = "org.gtk.Actions.Activate";
const STRING_TYPE: &[u8] = b"s\0";
const USAGE:&str="notch push TITLE [--body TEXT] [--progress 0-100] [--id ID] [--tone red|green|yellow|blue] [--icon NAME] [--duration SECONDS] [--open URL] [--urgent]\nnotch push --clear --id ID";
#[link(name = "glib-2.0")]
extern "C" {
    fn g_variant_print(value: Obj, annotate: Int) -> *mut std::ffi::c_char;
    fn g_variant_get_string(value: Obj, length: *mut usize) -> Str;
    fn g_variant_ref_sink(value: Obj) -> Obj;
    fn g_variant_unref(value: Obj);
}
pub(crate) unsafe fn register(app: Obj) {
    let action = g_simple_action_new(cs(ACTION).as_ptr(), STRING_TYPE.as_ptr());
    signal!(action, "activate", receive);
    g_action_map_add_action(app, action);
    g_object_unref(action);
}
unsafe extern "C" fn receive(_: Obj, value: Obj, _: Obj) {
    let bytes = CStr::from_ptr(g_variant_get_string(value, null_mut())).to_bytes();
    if let (Some(u), Ok(args)) = (crate::ui(), serde_json::from_slice::<Vec<String>>(bytes)) {
        if let Ok(request) = super::request::parse(&args) {
            u.push.receive(request);
        }
    }
}
pub(crate) fn run() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(ACTION) {
        return None;
    }
    let args: Vec<_> = args.collect();
    if args.is_empty() || args.iter().any(|arg| arg == "--help") {
        println!("{USAGE}");
        return Some(0);
    }
    if let Err(error) = super::request::parse(&args) {
        eprintln!("{error}");
        return Some(1);
    }
    let json = serde_json::to_string(&args).expect("string list is serializable");
    Some(send(ACTION, &json).map_or_else(|e| { eprintln!("{e}"); 1 }, |_| 0))
}
pub(crate) fn send(action: &str, json: &str) -> Result<(), String> {
    let variant = unsafe {
        let value = g_variant_ref_sink(g_variant_new_string(cs(json).as_ptr()));
        let printed = g_variant_print(value, FALSE);
        let argument = format!("[<{}>]", CStr::from_ptr(printed).to_string_lossy());
        g_free(printed.cast());
        g_variant_unref(value);
        argument
    };
    let result = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            crate::APP_ID,
            "--object-path",
            OBJECT_PATH,
            "--method",
            ACTIVATE_METHOD,
            action,
            &variant,
            "{}",
        ])
        .output();
    match result {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => Err(format!("Notch: {}", String::from_utf8_lossy(&out.stderr).trim())),
        Err(error) => Err(format!("Could not send {action}: {error}")),
    }
}
