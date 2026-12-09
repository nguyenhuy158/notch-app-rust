use super::*;
use std::{ffi::OsStr, process::Command};
const COPY_FILES: Int = 1;
const EMAIL: Int = 2;
const BLUETOOTH: Int = 3;
const CANCEL_SHARE: Int = -6;
const EMAIL_PROGRAM: &str = "xdg-email";
const BT_PROGRAM: &str = "bluetooth-sendto";
const ATTACH: &str = "--attach";
const URI_LIST: &[u8] = b"text/uri-list\0";
const COPIED_FILES: &[u8] = b"x-special/gnome-copied-files\0";
const COPIED_FORMAT: UInt = 1;
#[repr(C)]
struct Target {
    target: *const i8,
    flags: UInt,
    info: UInt,
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_dialog_new() -> Obj;
    fn gtk_dialog_get_content_area(dialog: Obj) -> Obj;
    fn gtk_dialog_add_button(dialog: Obj, title: Str, reply: Int) -> Obj;
    fn gtk_window_set_modal(w: Obj, on: Int);
    fn gtk_window_set_position(w: Obj, pos: Int);
    fn gtk_window_set_transient_for(w: Obj, parent: Obj);
    fn gtk_clipboard_get(atom: Obj) -> Obj;
    fn gtk_clipboard_set_with_data(
        c: Obj,
        targets: *const Target,
        n: UInt,
        get: unsafe extern "C" fn(Obj, Obj, UInt, Obj),
        clear: unsafe extern "C" fn(Obj, Obj),
        data: Obj,
    ) -> Int;
    fn gtk_selection_data_get_target(data: Obj) -> Obj;
    fn gtk_selection_data_set(data: Obj, t: Obj, format: Int, b: *const u8, len: Int);
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_atom_intern(name: Str, only: Int) -> Obj;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_find_program_in_path(name: Str) -> *mut i8;
}
#[derive(Default)]
struct Copies {
    uris: Vec<CString>,
}
unsafe extern "C" fn provide(_: Obj, data: Obj, kind: UInt, ptr: Obj) {
    let c = &*ptr.cast::<Copies>();
    if kind == COPIED_FORMAT {
        let mut out = b"copy".to_vec();
        for uri in &c.uris {
            out.push(b'\n');
            out.extend_from_slice(uri.as_bytes());
        }
        const BYTE_BITS: Int = 8;
        gtk_selection_data_set(
            data,
            gtk_selection_data_get_target(data),
            BYTE_BITS,
            out.as_ptr(),
            out.len() as Int,
        );
    } else {
        let mut uris: Vec<_> = c.uris.iter().map(|u| u.as_ptr()).collect();
        uris.push(null());
        gtk_selection_data_set_uris(data, uris.as_mut_ptr());
    }
}
unsafe extern "C" fn free(_: Obj, data: Obj) {
    drop(Box::from_raw(data.cast::<Copies>()));
}
unsafe fn copy(paths: &[PathBuf]) -> bool {
    let mut c = Copies::default();
    for p in paths {
        with_uri(p, |uri| c.uris.push(CStr::from_ptr(uri).to_owned()));
    }
    if c.uris.len() != paths.len() {
        return false;
    }
    let targets = [
        Target {
            target: URI_LIST.as_ptr().cast(),
            flags: 0,
            info: 0,
        },
        Target {
            target: COPIED_FILES.as_ptr().cast(),
            flags: 0,
            info: COPIED_FORMAT,
        },
    ];
    let data = Box::into_raw(Box::new(c)).cast();
    let clip = gtk_clipboard_get(gdk_atom_intern(cs("CLIPBOARD").as_ptr(), FALSE));
    let ok = gtk_clipboard_set_with_data(
        clip,
        targets.as_ptr(),
        targets.len() as UInt,
        provide,
        free,
        data,
    ) != FALSE;
    if !ok {
        free(clip, data);
    }
    ok
}
unsafe fn installed(name: &str) -> bool {
    let p = g_find_program_in_path(cs(name).as_ptr());
    if p.is_null() {
        false
    } else {
        g_free(p.cast());
        true
    }
}
fn compose(method: Int, paths: &[PathBuf]) -> Command {
    let mut c = Command::new(if method == EMAIL {
        EMAIL_PROGRAM
    } else {
        BT_PROGRAM
    });
    for p in paths {
        if method == EMAIL {
            c.arg(ATTACH);
        }
        c.arg(p.as_os_str());
    }
    c
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(cb: Idle, data: Obj) -> UInt;
}
unsafe extern "C" fn failed(_: Obj) -> Int {
    if let Some(u) = ui() {
        notice(u, "The sharing application could not open.");
    }
    FALSE
}
pub(super) unsafe extern "C" fn choose(_: Obj, _: Obj) {
    let Some(u) = ui() else {
        return;
    };
    let paths = u.files.selection.selected();
    if paths.is_empty() {
        notice(u, "Select files to share.");
        return;
    }
    if !u
        .files
        .data
        .borrow()
        .as_ref()
        .is_some_and(|s| paths.iter().all(|p| s.available(p)))
    {
        notice(u, "A selected file is unavailable.");
        return;
    }
    let d = gtk_dialog_new();
    let title = if paths.len() == 1 {
        language::text("Share file").into()
    } else {
        if language::vietnamese() { format!("Chia sẻ {} tệp", paths.len()) } else { format!("Share {} files", paths.len()) }
    };
    gtk_window_set_title(d, cs(&title).as_ptr());
    gtk_window_set_transient_for(d, u.window);
    gtk_window_set_modal(d, TRUE);
    const CENTER: Int = 1;
    gtk_window_set_position(d, CENTER);
    let body = gtk_dialog_get_content_area(d);
    let names: Vec<_> = paths
        .iter()
        .map(|p| {
            p.file_name()
                .unwrap_or_else(|| OsStr::new("/"))
                .to_string_lossy()
        })
        .collect();
    let list = text_label(&names.join("\n"), "share-names");
    gtk_label_set_ellipsize(list, ELLIPSIZE_END);
    gtk_label_set_max_width_chars(list, 50);
    let scroll = gtk_scrolled_window_new(null_mut(), null_mut());
    gtk_scrolled_window_set_policy(scroll, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    gtk_widget_set_size_request(scroll, 250, 86);
    gtk_container_add(scroll, list);
    pack(body, scroll, true);
    gtk_dialog_add_button(d, cs(language::text("Cancel")).as_ptr(), CANCEL_SHARE);
    gtk_dialog_add_button(d, cs(language::text("Copy files")).as_ptr(), COPY_FILES);
    if paths.iter().all(|p| p.is_file()) {
        if installed(EMAIL_PROGRAM) {
            gtk_dialog_add_button(d, cs("Email…").as_ptr(), EMAIL);
        }
        if installed(BT_PROGRAM) {
            gtk_dialog_add_button(d, cs("Bluetooth…").as_ptr(), BLUETOOTH);
        }
    }
    u.files.dialog.set(true);
    cancel(&u.leave);
    gtk_widget_show_all(d);
    let reply = gtk_dialog_run(d);
    gtk_widget_destroy(d);
    u.files.dialog.set(false);
    if !u
        .files
        .data
        .borrow()
        .as_ref()
        .is_some_and(|s| paths.iter().all(|p| s.available(p)))
    {
        return;
    }
    match reply {
        COPY_FILES => {
            if copy(&paths) {
                notice(u, "Files copied.");
            } else {
                notice(u, "Could not copy the files.");
            }
        }
        EMAIL | BLUETOOTH => match compose(reply, &paths).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    if !child.wait().is_ok_and(|s| s.success()) {
                        g_idle_add(failed, null_mut());
                    }
                });
            }
            Err(_) => notice(u, "The sharing application could not open."),
        },
        _ => {}
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn email_attaches_each_original_path_as_one_argument() {
        let a = PathBuf::from("/tmp/A new note.txt");
        let b = PathBuf::from("/tmp/B.png");
        let c = compose(EMAIL, &[a.clone(), b.clone()]);
        assert_eq!(
            c.get_args().collect::<Vec<_>>(),
            [
                OsStr::new(ATTACH),
                a.as_os_str(),
                OsStr::new(ATTACH),
                b.as_os_str()
            ]
        );
    }
}
