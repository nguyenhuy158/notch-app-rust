use super::*;
use crate::shelf::{save_drop, state_file, DROP_FOLDER};

const LINK_HEADER: &str = "[InternetShortcut]\nURL=";
const LINK_EXTENSION: &str = "url";
const TEXT_EXTENSION: &str = "txt";
const PNG: &str = "png";

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_drag_dest_add_text_targets(widget: Obj);
    fn gtk_drag_dest_add_image_targets(widget: Obj);
    fn gtk_selection_data_get_text(data: Obj) -> *mut std::ffi::c_char;
    fn gtk_selection_data_get_pixbuf(data: Obj) -> Obj;
}
#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    fn gdk_pixbuf_save_to_bufferv(
        image: Obj,
        buffer: *mut *mut u8,
        size: *mut usize,
        format: Str,
        keys: *mut Str,
        values: *mut Str,
        error: *mut Obj,
    ) -> Int;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_uri_parse(uri: Str, flags: Int, error: *mut Obj) -> Obj;
    fn g_uri_get_host(uri: Obj) -> Str;
    fn g_uri_get_scheme(uri: Obj) -> Str;
    fn g_uri_unref(uri: Obj);
}

pub(super) unsafe fn register(window: Obj) {
    gtk_drag_dest_add_image_targets(window);
    gtk_drag_dest_add_text_targets(window);
}
fn web_link(text: &str) -> Option<CString> {
    if text.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let raw = CString::new(text).ok()?;
    unsafe {
        let uri = g_uri_parse(raw.as_ptr(), 0, null_mut());
        if uri.is_null() {
            return None;
        }
        let host = g_uri_get_host(uri);
        let scheme = CStr::from_ptr(g_uri_get_scheme(uri)).to_bytes();
        let valid = !host.is_null()
            && *host != 0
            && (scheme.eq_ignore_ascii_case(b"http") || scheme.eq_ignore_ascii_case(b"https"));
        g_uri_unref(uri);
        valid.then_some(raw)
    }
}
pub(super) fn link_target(path: &Path) -> Option<CString> {
    if path.extension()?.to_str()? != LINK_EXTENSION
        || path.parent()? != state_file(DROP_FOLDER).ok()?
    {
        return None;
    }
    let body = std::fs::read_to_string(path).ok()?;
    web_link(body.strip_prefix(LINK_HEADER)?.trim_end())
}
fn save_link(link: &CStr) -> std::io::Result<PathBuf> {
    let body = format!("{LINK_HEADER}{}\n", link.to_string_lossy());
    save_drop("Link", LINK_EXTENSION, body.as_bytes())
}
pub(crate) unsafe fn save_image(image: Obj, name: &str) -> Option<PathBuf> {
    with_png(image, |bytes| save_drop(name, PNG, bytes).ok())
}
pub(crate) unsafe fn with_png(
    image: Obj,
    write: impl FnOnce(&[u8]) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let mut buffer = null_mut();
    let mut size = 0;
    let ok = gdk_pixbuf_save_to_bufferv(
        image,
        &mut buffer,
        &mut size,
        cs(PNG).as_ptr(),
        null_mut(),
        null_mut(),
        null_mut(),
    );
    if ok == FALSE {
        return None;
    }
    let result = write(std::slice::from_raw_parts(buffer, size));
    g_free(buffer.cast());
    result
}
pub(super) unsafe fn receive(u: &Ui, data: Obj) -> bool {
    let mut paths = Vec::new();
    let mut created = Vec::new();
    let uris = gtk_selection_data_get_uris(data);
    if !uris.is_null() {
        let mut cursor = uris;
        while !(*cursor).is_null() {
            if let Some(path) = native_uri(*cursor) {
                paths.push(path);
            } else if let Some(link) = CStr::from_ptr(*cursor).to_str().ok().and_then(web_link) {
                created.extend(save_link(&link).ok());
            }
            cursor = cursor.add(1);
        }
        g_strfreev(uris);
    } else {
        let image = gtk_selection_data_get_pixbuf(data);
        if image.is_null() {
            let raw = gtk_selection_data_get_text(data);
            if !raw.is_null() {
                let text = CStr::from_ptr(raw).to_string_lossy();
                if !text.trim().is_empty() {
                    created.extend(
                        match web_link(text.trim()) {
                            Some(link) => save_link(&link),
                            None => save_drop("Text", TEXT_EXTENSION, text.as_bytes()),
                        }
                        .ok(),
                    );
                }
                g_free(raw.cast());
            }
        } else {
            created.extend(save_image(image, "Image"));
            g_object_unref(image);
        }
    }
    if paths.is_empty() && created.is_empty() {
        notice(u, "Could not import this drop.");
        return false;
    }
    paths.extend(created.iter().cloned());
    let accepted = add_paths(u, paths);
    if !accepted {
        for path in created {
            let _ = std::fs::remove_file(path);
        }
    }
    accepted
}

#[cfg(test)]
mod tests {
    use super::web_link;
    #[test]
    fn accepts_only_web_links_with_a_host() {
        assert!(web_link("HTTPS://example.org/a?q=1#fragment").is_some());
        for value in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https:///page",
            "text",
            "https://example.org/\nExec=test",
        ] {
            assert!(web_link(value).is_none());
        }
    }
}
