use super::*;
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
const WIDTH: Int = 540;
const HEIGHT: Int = 350;
const TEXT_LIMIT: usize = 32768;
const PIXEL_LIMIT: i64 = 64 * 1024 * 1024;
const LEFT: UInt = 0xff51;
const RIGHT: UInt = 0xff53;
pub(super) const SPACE: UInt = 0x20;
const PREVIOUS: Int = 1;
const NEXT: Int = 2;
const SYSTEM: Int = 3;
const CLOSE: Int = -7;
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_dialog_new() -> Obj;
    fn gtk_dialog_add_button(dialog: Obj, label: Str, response: Int) -> Obj;
    fn gtk_dialog_get_content_area(dialog: Obj) -> Obj;
    fn gtk_dialog_response(dialog: Obj, response: Int);
    fn gtk_window_set_transient_for(dialog: Obj, parent: Obj);
    fn gtk_window_set_modal(dialog: Obj, on: Int);
    fn gtk_window_set_position(w: Obj, position: Int);
    fn gtk_window_set_default_size(w: Obj, width: Int, height: Int);
    fn gtk_widget_set_sensitive(w: Obj, on: Int);
    fn gtk_text_view_new() -> Obj;
    fn gtk_text_view_set_editable(w: Obj, on: Int);
    fn gtk_text_view_set_cursor_visible(w: Obj, on: Int);
    fn gtk_text_view_set_monospace(w: Obj, on: Int);
    fn gtk_text_view_set_wrap_mode(w: Obj, mode: Int);
    fn gtk_text_view_get_buffer(w: Obj) -> Obj;
    fn gtk_text_buffer_set_text(buf: Obj, text: Str, length: Int);
    fn gtk_image_new_from_pixbuf(p: Obj) -> Obj;
}
#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    fn gdk_pixbuf_get_file_info(path: Str, width: *mut Int, height: *mut Int) -> Obj;
    fn gdk_pixbuf_new_from_file_at_scale(
        path: Str,
        width: Int,
        height: Int,
        preserve: Int,
        err: *mut Obj,
    ) -> Obj;
}
fn excerpt(bytes: &[u8]) -> Option<&str> {
    let part = &bytes[..bytes.len().min(TEXT_LIMIT)];
    let text = match std::str::from_utf8(part) {
        Ok(text) => text,
        Err(e) if e.error_len().is_none() && bytes.len() > TEXT_LIMIT => {
            std::str::from_utf8(&part[..e.valid_up_to()]).ok()?
        }
        Err(_) => return None,
    };
    (!text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r')))
    .then_some(text)
}
unsafe fn contents(path: &Path) -> (Obj, bool) {
    let Some(meta) = path.metadata().ok() else {
        return (text_label(language::text("File unavailable"), "preview-status"), false);
    };
    if meta.is_dir() {
        return (text_label(language::text("Folder"), "preview-status"), true);
    }
    if !meta.is_file() {
        return (text_label(language::text("Preview unavailable"), "preview-status"), false);
    }
    if let Ok(raw) = CString::new(path.as_os_str().as_bytes()) {
        let (mut width, mut height) = (0, 0);
        if !gdk_pixbuf_get_file_info(raw.as_ptr(), &mut width, &mut height).is_null()
            && width > 0
            && height > 0
            && i64::from(width) * i64::from(height) <= PIXEL_LIMIT
        {
            let pix =
                gdk_pixbuf_new_from_file_at_scale(raw.as_ptr(), WIDTH, HEIGHT, TRUE, null_mut());
            if !pix.is_null() {
                let img = gtk_image_new_from_pixbuf(pix);
                g_object_unref(pix);
                return (img, false);
            }
        }
    }
    let mut bytes = Vec::new();
    if let Ok(file) = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
    {
        if file.metadata().is_ok_and(|m| m.is_file())
            && file
                .take(TEXT_LIMIT as u64 + 1)
                .read_to_end(&mut bytes)
                .is_ok()
        {
            if let Some(text) = excerpt(&bytes) {
                let w = gtk_text_view_new();
                gtk_text_view_set_editable(w, FALSE);
                gtk_text_view_set_cursor_visible(w, FALSE);
                gtk_text_view_set_monospace(w, TRUE);
                const WORD_CHAR: Int = 3;
                gtk_text_view_set_wrap_mode(w, WORD_CHAR);
                gtk_text_buffer_set_text(
                    gtk_text_view_get_buffer(w),
                    text.as_ptr().cast(),
                    text.len() as Int,
                );
                let scroll = gtk_scrolled_window_new(null_mut(), null_mut());
                gtk_container_add(scroll, w);
                return (scroll, false);
            }
        }
    }
    (
        text_label(&format!("{} bytes", meta.len()), "preview-status"),
        true,
    )
}
unsafe extern "C" fn key(dialog: Obj, e: Obj, _: Obj) -> Int {
    let mut code = 0;
    if gdk_event_get_keyval(e, &mut code) == FALSE {
        return FALSE;
    }
    let action = match code {
        LEFT => PREVIOUS,
        RIGHT => NEXT,
        SPACE | ESCAPE => CLOSE,
        _ => return FALSE,
    };
    gtk_dialog_response(dialog, action);
    TRUE
}
pub(super) unsafe extern "C" fn open(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        show(u);
    }
}
pub(super) unsafe fn show(u: &Ui) {
    let paths = u.files.selection.selected();
    if paths.is_empty() {
        notice(u, "Select a file to preview.");
        return;
    }
    u.files.dialog.set(true);
    cancel(&u.leave);
    let d = gtk_dialog_new();
    gtk_window_set_transient_for(d, u.window);
    const CENTER_ON_SCREEN: Int = 1;
    gtk_window_set_position(d, CENTER_ON_SCREEN);
    gtk_window_set_modal(d, TRUE);
    gtk_window_set_default_size(d, WIDTH, HEIGHT);
    let prev = gtk_dialog_add_button(d, cs(language::text("Previous")).as_ptr(), PREVIOUS);
    let next = gtk_dialog_add_button(d, cs(language::text("Next")).as_ptr(), NEXT);
    let system = gtk_dialog_add_button(d, cs(language::text("System preview")).as_ptr(), SYSTEM);
    gtk_dialog_add_button(d, cs(language::text("Close")).as_ptr(), CLOSE);
    signal!(d, "key-press-event", key);
    let body = gtk_dialog_get_content_area(d);
    let mut index = 0;
    loop {
        let path = &paths[index];
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        gtk_window_set_title(
            d,
            cs(&format!(
                "{} · {name} ({}/{})",
                language::text("Quick Look"),
                index + 1,
                paths.len()
            ))
            .as_ptr(),
        );
        let available = u
            .files
            .data
            .borrow()
            .as_ref()
            .is_some_and(|s| s.available(path));
        let (view, external) = if available {
            contents(path)
        } else {
            (text_label(language::text("File unavailable"), "preview-status"), false)
        };
        pack(body, view, true);
        gtk_widget_show_all(d);
        gtk_widget_set_visible(system, external as Int);
        gtk_widget_set_sensitive(prev, (index > 0) as Int);
        gtk_widget_set_sensitive(next, (index + 1 < paths.len()) as Int);
        let reply = gtk_dialog_run(d);
        gtk_widget_destroy(view);
        match reply {
            PREVIOUS => index = index.saturating_sub(1),
            NEXT => index = (index + 1).min(paths.len() - 1),
            SYSTEM if available => {
                let result = std::process::Command::new("sushi").arg(path).spawn();
                match result {
                    Ok(mut child) => {
                        std::thread::spawn(move || {
                            let _ = child.wait();
                        });
                    }
                    Err(_) => notice(u, "Install GNOME Sushi to preview this file type."),
                }
                break;
            }
            _ => break,
        }
    }
    gtk_widget_destroy(d);
    u.files.dialog.set(false);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_previews_skip_binary_and_stop_on_utf8_boundaries() {
        assert_eq!(excerpt(b"one\ntwo"), Some("one\ntwo"));
        assert!(excerpt(b"PK\0\x03").is_none());
        let mut bytes = vec![b'a'; TEXT_LIMIT - 1];
        bytes.extend_from_slice("ế".as_bytes());
        assert_eq!(excerpt(&bytes).unwrap().len(), TEXT_LIMIT - 1);
    }
}
