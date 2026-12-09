#[path = "../../shared/premium.rs"]
mod verification;
use crate::{gtk::*, language, pack, ui};
use std::{cell::RefCell, ffi::CStr, fs, io, os::unix::ffi::OsStrExt, ptr};
const FILE: &str = "notch/premium.key";
const TITLE: &str = "Roost Premium";
const PLACEHOLDER: &str = "ROOST-…";
const ACTIVATE: Int = 1;
const REMOVE: Int = 2;
const CLOSE: Int = -7;
const BORDER: UInt = 16;
const OWNER_ONLY: Int = 0o600;
const ATOMIC: Int = 1;
thread_local! {static OWNER:RefCell<Option<String>>=const{RefCell::new(None)};}
extern "C" {
    fn gtk_dialog_new() -> Obj;
    fn gtk_dialog_get_content_area(dialog: Obj) -> Obj;
    fn gtk_dialog_add_button(dialog: Obj, label: Str, response: Int) -> Obj;
    fn gtk_dialog_set_default_response(dialog: Obj, response: Int);
    fn gtk_entry_new() -> Obj;
    fn gtk_entry_set_visibility(entry: Obj, visible: Int);
    fn gtk_entry_set_placeholder_text(entry: Obj, s: Str);
    fn gtk_entry_set_activates_default(entry: Obj, yes: Int);
    fn gtk_entry_get_text(entry: Obj) -> Str;
    fn gtk_window_set_transient_for(dialog: Obj, owner: Obj);
    fn gtk_container_set_border_width(widget: Obj, width: UInt);
    fn gtk_label_set_line_wrap(label: Obj, wrap: Int);
    fn g_file_set_contents_full(
        path: Str,
        contents: Str,
        length: isize,
        flags: Int,
        mode: Int,
        error: *mut Obj,
    ) -> Int;
}
fn save(value: Option<&str>) -> io::Result<()> {
    let path = crate::shelf::state_file(FILE)?;
    if let Some(key) = value {
        fs::create_dir_all(
            path.parent()
                .ok_or_else(|| io::Error::other("Missing state directory"))?,
        )?;
        let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
        if unsafe {
            g_file_set_contents_full(
                path.as_ptr(),
                cs(key).as_ptr(),
                key.len() as isize,
                ATOMIC,
                OWNER_ONLY,
                ptr::null_mut(),
            )
        } == FALSE
        {
            return Err(io::Error::other("Could not save gift key"));
        }
    } else if let Err(e) = fs::remove_file(path) {
        if e.kind() != io::ErrorKind::NotFound {
            return Err(e);
        }
    }
    Ok(())
}
pub fn start() {
    let owner = crate::shelf::state_file(FILE)
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| verification::owner(&s));
    OWNER.replace(owner);
}
unsafe fn add(d: Obj, key: &str, action: Int) {
    gtk_dialog_add_button(d, cs(language::text(key)).as_ptr(), action);
}
unsafe fn dialog(msg: &str) -> (Obj, Obj, Obj) {
    let d = gtk_dialog_new();
    gtk_window_set_title(d, cs(TITLE).as_ptr());
    if let Some(u) = ui() {
        gtk_window_set_transient_for(d, u.window)
    }
    let area = gtk_dialog_get_content_area(d);
    gtk_container_set_border_width(area, BORDER);
    let hint = gtk_label_new(cs(msg).as_ptr());
    gtk_label_set_line_wrap(hint, TRUE);
    gtk_label_set_xalign(hint, 0.);
    pack(area, hint, false);
    (d, area, hint)
}
unsafe fn activated(owner: &str) {
    let msg = format!("{} {owner}", language::text("Gift key for"));
    let (d, _, hint) = dialog(&msg);
    add(d, "Remove key", REMOVE);
    add(d, "Close", CLOSE);
    gtk_dialog_set_default_response(d, CLOSE);
    gtk_widget_show_all(d);
    while gtk_dialog_run(d) == REMOVE {
        if save(None).is_ok() {
            OWNER.replace(None);
            break;
        }
        gtk_label_set_text(
            hint,
            cs(language::text("Could not save the change.")).as_ptr(),
        );
    }
    gtk_widget_destroy(d);
}
pub unsafe extern "C" fn choose(_: Obj, _: Obj) {
    if let Some(owner) = OWNER.with_borrow(Clone::clone) {
        activated(&owner);
        return;
    }
    let (d, area, hint) = dialog(language::text(
        "Enter a gift key to verify it on this computer. All features are free.",
    ));
    let field = gtk_entry_new();
    gtk_entry_set_visibility(field, FALSE);
    gtk_entry_set_placeholder_text(field, cs(PLACEHOLDER).as_ptr());
    gtk_entry_set_activates_default(field, TRUE);
    pack(area, field, false);
    add(d, "Cancel", CLOSE);
    add(d, "Activate", ACTIVATE);
    gtk_dialog_set_default_response(d, ACTIVATE);
    gtk_widget_show_all(d);
    while gtk_dialog_run(d) == ACTIVATE {
        let key = CStr::from_ptr(gtk_entry_get_text(field)).to_string_lossy();
        if let Some(owner) = verification::owner(&key) {
            if save(Some(key.trim())).is_ok() {
                OWNER.replace(Some(owner.clone()));
                gtk_widget_destroy(d);
                activated(&owner);
                return;
            }
            gtk_label_set_text(
                hint,
                cs(language::text("Could not save the change.")).as_ptr(),
            );
        } else {
            gtk_label_set_text(
                hint,
                cs(language::text(
                    "Invalid gift key. Check the key and try again.",
                ))
                .as_ptr(),
            );
        }
    }
    gtk_widget_destroy(d)
}
