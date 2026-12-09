use super::*;
mod cassette;
pub(super) mod drops;
mod pixel;
mod themed;
mod vangogh;
use crate::media::skin::Skin;
mod locations;
mod preview;
pub(super) mod selection;
mod sharing;
use crate::shelf::{now, Shelf, EXPIRY_OPTIONS};
use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_check_button_new_with_label(label: Str) -> Obj;
    fn gtk_toggle_button_get_active(button: Obj) -> Int;
    fn gtk_toggle_button_set_active(button: Obj, on: Int);
    fn gtk_bin_get_child(w: Obj) -> Obj;
    fn gtk_combo_box_text_remove_all(w: Obj);
    fn gtk_combo_box_text_new() -> Obj;
    fn gtk_combo_box_text_append_text(combo: Obj, text: Str);
    fn gtk_combo_box_set_active(combo: Obj, index: Int);
    fn gtk_combo_box_get_active(combo: Obj) -> Int;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_timeout_add_seconds(delay: UInt, callback: Idle, data: Obj) -> UInt;
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_get(object: Obj, property: Str, ...);
}
const POPUP_PROPERTY: &str = "popup-shown";
const SAVE_RETRY_SECONDS: u32 = 3600;
const FILE_ICON_SIZE: i32 = 22;
const FILENAME_CHARS: i32 = 13;
const FALLBACK_ICON: &str = "text-x-generic-symbolic";
const ICON_ATTRIBUTE: &str = "standard::symbolic-icon";
const PATH_KEY: &str = "notch-file-path";
pub(super) const OPEN_SHELF: (i32, i32) = (560, 198);
pub(super) struct Panel {
    pub(super) button: Obj,
    body: Obj,
    items: Obj,
    empty: Obj,
    scroll: Obj,
    add: Obj,
    chest: pixel::Chest,
    case: themed::Zone,
    style: Cell<Skin>,
    pending_paint: RefCell<std::collections::HashSet<PathBuf>>,
    notice: Obj,
    expiry: Obj,
    visible: Cell<bool>,
    expiry_timer: Cell<UInt>,
    changing_expiry: Cell<bool>,
    pub(super) watcher: RefCell<Option<crate::screenshots::Watch>>,
    screenshots: Obj,
    restoring_screenshots: Cell<bool>,
    pub dialog: Cell<bool>,
    data: RefCell<Option<Shelf>>,
    selection: selection::Selection,
    locations: RefCell<locations::Watch>,
}
pub(super) unsafe fn class(w: Obj, c: &str, on: bool) {
    let ctx = gtk_widget_get_style_context(w);
    let c = cs(c);
    if on {
        gtk_style_context_add_class(ctx, c.as_ptr())
    } else {
        gtk_style_context_remove_class(ctx, c.as_ptr())
    }
}
unsafe fn text_label(t: &str, n: &str) -> Obj {
    let w = gtk_label_new(cs(t).as_ptr());
    name(w, n);
    gtk_label_set_xalign(w, 0.);
    w
}
unsafe fn notice(u: &Ui, s: &'static str) {
    language::label(u.files.notice, s);
    gtk_widget_set_visible(u.files.notice, (!s.is_empty()) as i32);
}
unsafe fn file_icon(path: &Path) -> Obj {
    let Ok(raw) = CString::new(path.as_os_str().as_bytes()) else {
        return icon(FALLBACK_ICON, FILE_ICON_SIZE);
    };
    let f = g_file_new_for_path(raw.as_ptr());
    let entry = g_file_query_info(f, cs(ICON_ATTRIBUTE).as_ptr(), 0, null_mut(), null_mut());
    let gicon = if entry.is_null() {
        null_mut()
    } else {
        g_file_info_get_symbolic_icon(entry)
    };
    let result = if gicon.is_null() {
        icon(FALLBACK_ICON, FILE_ICON_SIZE)
    } else {
        let i = gtk_image_new_from_gicon(gicon, GTK_ICON_BUTTON);
        gtk_image_set_pixel_size(i, FILE_ICON_SIZE);
        i
    };
    if !entry.is_null() {
        g_object_unref(entry);
    }
    g_object_unref(f);
    result
}
impl Panel {
    pub(super) unsafe fn new(header: Obj, root: Obj, window: Obj) -> Self {
        let tab = gtk_button_new();
        gtk_button_set_image(tab, icon("folder-open-symbolic", HEADER_TAB_ICON));
        crate::language::tooltip(tab, "File shelf");
        pack(header, tab, false);
        signal!(tab, "clicked", tab_clicked);
        let body = gtk_box_new(VERTICAL, 2);
        name(body, "shelf");
        let content = gtk_box_new(HORIZONTAL, 12);
        name(content, "shelf-content");
        let scroll = gtk_scrolled_window_new(null_mut(), null_mut());
        gtk_scrolled_window_set_policy(scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_NEVER);
        let items = gtk_box_new(HORIZONTAL, 6);
        gtk_container_add(scroll, items);
        let empty = text_label("Drop files, links, text or images here", "drop-label");
        language::label(empty, "Drop files, links, text or images here");
        gtk_label_set_xalign(empty, 0.5);
        pack(content, empty, true);
        pack(content, scroll, true);
        let add = button("list-add-symbolic", "Add files");
        language::tooltip(add, "Add files");
        pack(content, add, false);
        let chest = pixel::Chest::new();
        pack(content, chest.root, true);
        let case = themed::Zone::new();
        pack(content, case.root, true);
        signal!(add, "clicked", chooser);
        pack(body, content, true);
        let settings = gtk_box_new(HORIZONTAL, 8);
        let preview = button("document-preview-symbolic", "Quick Look");
        language::tooltip(preview, "Quick Look");
        signal!(preview, "clicked", preview::open);
        pack(settings, preview, false);
        let prompt = text_label("Remove from shelf after", "shelf-expiry-label");
        language::label(prompt, "Remove from shelf after");
        let screenshots = gtk_check_button_new_with_label(cs("Import screenshots").as_ptr());
        language::label(gtk_bin_get_child(screenshots), "Import screenshots");
        language::tooltip(
            screenshots,
            "Import new files from Pictures/Screenshots and clipboard captures from supported screenshot tools",
        );
        pack(settings, screenshots, true);
        pack(settings, prompt, false);
        let expiry = gtk_combo_box_text_new();
        language::tooltip(expiry, "Remove from shelf after");
        pack(settings, expiry, false);
        let share = button("send-to-symbolic", "Share files");
        language::tooltip(share, "Share files");
        signal!(share, "clicked", sharing::choose);
        pack(settings, share, false);
        pack(body, settings, false);
        let note = text_label("", "shelf-status");
        pack(body, note, false);
        pack(root, body, true);
        gtk_drag_dest_set(window, CUSTOM_DROP, null_mut(), 0, COPY);
        gtk_drag_dest_add_uri_targets(window);
        drops::register(window);
        gtk_drag_dest_set_track_motion(window, TRUE);
        signal!(window, "drag-motion", motion);
        signal!(window, "drag-leave", drag_leave);
        signal!(window, "drag-drop", accept);
        signal!(window, "drag-data-received", dropped);
        Self {
            button: tab,
            body,
            items,
            empty,
            scroll,
            add,
            chest,
            case,
            pending_paint: RefCell::default(),
            style: Cell::new(Skin::Standard),
            notice: note,
            expiry,
            visible: Cell::new(false),
            expiry_timer: Cell::new(0),
            changing_expiry: Cell::new(false),
            watcher: RefCell::new(None),
            screenshots,
            restoring_screenshots: Cell::new(false),
            dialog: Cell::new(false),
            data: RefCell::new(Shelf::user().ok()),
            selection: selection::Selection::default(),
            locations: RefCell::default(),
        }
    }
    pub(super) unsafe fn display(&self, visible: bool) {
        if self.visible.replace(visible) != visible && visible {
            if let Some(u) = ui() {
                prune_now(u);
                locations::refresh(u);
            }
        }
        let style = crate::media::current_skin();
        if visible
            && (self.style.replace(style) != style || !self.pending_paint.borrow().is_empty())
        {
            if let Some(u) = ui() {
                draw_files(u);
            }
        }
        gtk_widget_set_visible(self.body, visible as i32);
        class(self.button, "selected", visible);
    }
    pub(super) unsafe fn language_changed(&self) {
        let active = gtk_combo_box_get_active(self.expiry);
        self.changing_expiry.set(true);
        gtk_combo_box_text_remove_all(self.expiry);
        for (_, title) in EXPIRY_OPTIONS {
            gtk_combo_box_text_append_text(self.expiry, cs(language::text(title)).as_ptr());
        }
        gtk_combo_box_set_active(self.expiry, active);
        self.changing_expiry.set(false);
        self.case.redraw();
    }
    pub(super) unsafe fn initialize(&self, u: &Ui) {
        self.language_changed();
        restore_expiry(u);
        signal!(self.expiry, "changed", expiry_changed);
        signal!(self.expiry, "notify::popup-shown", expiry_popup);
        gtk_widget_hide(self.notice);
        prune_now(u);
        draw_files(u);
        if self.data.borrow().is_none() {
            notice(u, "Could not read the saved shelf.");
        }
        let enabled = crate::screenshots::enabled();
        if enabled {
            *self.watcher.borrow_mut() = crate::screenshots::Watch::start();
        }
        gtk_toggle_button_set_active(self.screenshots, enabled as Int);
        if enabled && self.watcher.borrow().is_none() {
            notice(u, "Could not watch the screenshot folder.");
        }
        signal!(self.screenshots, "toggled", screenshot_toggle);
        self.display(false);
    }
}
unsafe extern "C" fn expiry_popup(combo: Obj, _: Obj, _: Obj) {
    if let Some(u) = ui() {
        let mut shown: Int = FALSE;
        g_object_get(
            combo,
            cs(POPUP_PROPERTY).as_ptr(),
            &mut shown as *mut Int,
            null::<i8>(),
        );
        u.files.dialog.set(shown != FALSE);
        if shown != FALSE {
            cancel(&u.leave);
        }
    }
}
unsafe fn restore_expiry(u: &Ui) {
    let days = u.files.data.borrow().as_ref().map_or(0, |s| s.expiry);
    if let Some(i) = EXPIRY_OPTIONS.iter().position(|&(v, _)| v == days) {
        u.files.changing_expiry.set(true);
        gtk_combo_box_set_active(u.files.expiry, i as Int);
        u.files.changing_expiry.set(false);
    }
}
unsafe fn schedule_expiry(u: &Ui) {
    cancel(&u.files.expiry_timer);
    if let Some(delay) = u
        .files
        .data
        .borrow()
        .as_ref()
        .and_then(|s| s.next_expiry(now()))
    {
        u.files
            .expiry_timer
            .set(g_timeout_add_seconds(delay, expired, null_mut()));
    }
}
unsafe fn prune_now(u: &Ui) {
    let result = u
        .files
        .data
        .borrow_mut()
        .as_mut()
        .map(|s| s.set_expiry(s.expiry, now()));
    match result {
        Some(Ok(changed)) => {
            if changed {
                draw_files(u);
            }
            schedule_expiry(u);
        }
        Some(Err(_)) => {
            notice(u, "Could not save the shelf.");
            cancel(&u.files.expiry_timer);
            u.files.expiry_timer.set(g_timeout_add_seconds(
                SAVE_RETRY_SECONDS,
                expired,
                null_mut(),
            ));
        }
        None => {}
    }
}
unsafe extern "C" fn expired(_: Obj) -> Int {
    if let Some(u) = ui() {
        u.files.expiry_timer.set(0);
        prune_now(u);
    }
    FALSE
}
unsafe extern "C" fn expiry_changed(w: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    if u.files.changing_expiry.get() {
        return;
    }
    let Some(&(days, _)) = EXPIRY_OPTIONS.get(gtk_combo_box_get_active(w) as usize) else {
        return;
    };
    let result = u
        .files
        .data
        .borrow_mut()
        .as_mut()
        .map(|s| s.set_expiry(days, now()));
    match result {
        Some(Ok(removed)) => {
            notice(u, "");
            if removed {
                draw_files(u);
            }
            schedule_expiry(u);
        }
        _ => {
            restore_expiry(u);
            notice(u, "Could not save shelf expiry.");
        }
    }
}
unsafe extern "C" fn screenshot_toggle(toggle: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    let panel = &u.files;
    if panel.restoring_screenshots.get() {
        return;
    }
    let requested = gtk_toggle_button_get_active(toggle) != FALSE;
    let next = if requested {
        crate::screenshots::Watch::start()
    } else {
        None
    };
    let result = if requested && next.is_none() {
        Err("Could not watch the screenshot folder.")
    } else {
        crate::screenshots::persist(requested)
            .map_err(|_| "Could not save screenshot import settings.")
    };
    match result {
        Ok(()) => {
            *panel.watcher.borrow_mut() = next;
            notice(u, "");
        }
        Err(message) => {
            panel.restoring_screenshots.set(true);
            gtk_toggle_button_set_active(toggle, (!requested) as Int);
            panel.restoring_screenshots.set(false);
            notice(u, message);
        }
    }
}
unsafe extern "C" fn tab_clicked(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        select_tab(u, Tab::Files);
    }
}
unsafe fn native_uri(s: Str) -> Option<PathBuf> {
    if s.is_null() {
        return None;
    }
    let f = g_file_new_for_uri(s);
    if f.is_null() {
        return None;
    }
    let mut path = None;
    if g_file_is_native(f) != FALSE {
        let raw = g_file_get_path(f);
        if !raw.is_null() {
            path = Some(PathBuf::from(std::ffi::OsStr::from_bytes(
                CStr::from_ptr(raw).to_bytes(),
            )));
            g_free(raw.cast());
        }
    }
    g_object_unref(f);
    path
}
unsafe fn with_uri(p: &Path, act: impl FnOnce(Str)) {
    let Ok(s) = CString::new(p.as_os_str().as_bytes()) else {
        return;
    };
    let f = g_file_new_for_path(s.as_ptr());
    let uri = g_file_get_uri(f);
    if !uri.is_null() {
        act(uri);
        g_free(uri.cast());
    }
    g_object_unref(f);
}
pub(super) unsafe fn add_paths(u: &Ui, paths: Vec<PathBuf>) -> bool {
    let result = u.files.data.borrow_mut().as_mut().map(|s| {
        let previous = s.entries.len();
        s.add(paths)
            .map(|ok| (ok, previous, previous != s.entries.len()))
    });
    match result {
        Some(Ok((true, previous, changed))) => {
            notice(u, "");
            if changed {
                schedule_expiry(u);
                if !u.files.visible.get() && crate::media::current_skin() == Skin::VanGogh {
                    if let Some(shelf) = u.files.data.borrow().as_ref() {
                        u.files.pending_paint.borrow_mut().extend(
                            shelf.entries[previous..]
                                .iter()
                                .map(|entry| entry.path.clone()),
                        );
                    }
                } else {
                    draw_items(u, previous);
                }
            }
            true
        }
        Some(Ok((false, _, _))) => {
            notice(u, "Choose an existing local file or folder.");
            false
        }
        _ => {
            notice(u, "Could not save the shelf.");
            false
        }
    }
}
unsafe extern "C" fn motion(window: Obj, ctx: Obj, _: Int, _: Int, time: UInt, _: Obj) -> Int {
    if gtk_drag_dest_find_target(window, ctx, null_mut()).is_null() {
        return FALSE;
    }
    if let Some(u) = ui() {
        select_tab(u, Tab::Files);
        class(u.files.body, "receiving", true);
        u.files.chest.target(true);
        u.files.case.target(true);
    }
    gdk_drag_status(ctx, COPY, time);
    TRUE
}
unsafe extern "C" fn accept(window: Obj, ctx: Obj, _: Int, _: Int, time: UInt, _: Obj) -> Int {
    let target = gtk_drag_dest_find_target(window, ctx, null_mut());
    if target.is_null() {
        return FALSE;
    }
    gtk_drag_get_data(window, ctx, target, time);
    TRUE
}
unsafe extern "C" fn drag_leave(_: Obj, _: Obj, _: UInt, _: Obj) {
    if let Some(u) = ui() {
        class(u.files.body, "receiving", false);
        u.files.chest.target(false);
        u.files.case.target(false);
    }
}
unsafe extern "C" fn dropped(
    _: Obj,
    ctx: Obj,
    _: Int,
    _: Int,
    data: Obj,
    _: UInt,
    time: UInt,
    _: Obj,
) {
    let mut accepted = false;
    if let Some(u) = ui() {
        accepted = drops::receive(u, data);
        class(u.files.body, "receiving", false);
        u.files.chest.target(false);
        u.files.case.target(false);
    }
    gtk_drag_finish(ctx, accepted as i32, FALSE, time);
}
unsafe fn file_path(w: Obj) -> Option<&'static PathBuf> {
    g_object_get_data(w, cs(PATH_KEY).as_ptr())
        .cast::<PathBuf>()
        .as_ref()
}
unsafe extern "C" fn release_path(p: Obj) {
    drop(Box::from_raw(p.cast::<PathBuf>()));
}
unsafe fn attach_path(w: Obj, p: &Path) {
    g_object_set_data_full(
        w,
        cs(PATH_KEY).as_ptr(),
        Box::into_raw(Box::new(p.to_path_buf())).cast(),
        Some(release_path),
    );
}
unsafe extern "C" fn outgoing(w: Obj, _: Obj, data: Obj, _: UInt, _: UInt, _: Obj) {
    let (Some(u), Some(path)) = (ui(), file_path(w)) else {
        return;
    };
    let shelf = u.files.data.borrow();
    let Some(shelf) = shelf.as_ref() else {
        return;
    };
    let mut uris = Vec::new();
    for item in u
        .files
        .selection
        .outgoing(path)
        .into_iter()
        .filter(|p| shelf.available(p))
    {
        with_uri(&item, |uri| uris.push(CStr::from_ptr(uri).to_owned()));
    }
    if !uris.is_empty() {
        let mut pointers: Vec<_> = uris.iter().map(|uri| uri.as_ptr()).collect();
        pointers.push(null());
        gtk_selection_data_set_uris(data, pointers.as_mut_ptr());
    }
}
unsafe extern "C" fn open_file(w: Obj, _: Obj) {
    if let (Some(path), Some(u)) = (file_path(w), ui()) {
        if !u
            .files
            .data
            .borrow()
            .as_ref()
            .is_some_and(|s| s.available(path))
        {
            notice(u, "Original file is unavailable.");
            return;
        }
        let launch = |uri| {
            if g_app_info_launch_default_for_uri(uri, null_mut(), null_mut()) == FALSE {
                notice(u, "Could not open this file.");
            }
        };
        if let Some(uri) = drops::link_target(path) {
            launch(uri.as_ptr());
        } else {
            with_uri(path, launch);
        }
    }
}
unsafe extern "C" fn remove_file(w: Obj, _: Obj) {
    if let (Some(p), Some(u)) = (file_path(w).cloned(), ui()) {
        let result = u.files.data.borrow_mut().as_mut().map(|s| s.remove(&p));
        if matches!(result, Some(Ok(()))) {
            schedule_expiry(u);
            notice(u, "");
            if !pixel::shatter(w, u) && !themed::eject(w) {
                draw_files(u);
            }
        } else {
            notice(u, "Could not remove the file from the shelf.");
        }
    }
}
unsafe fn draw_files(u: &Ui) {
    draw_items(u, usize::MAX);
}
unsafe fn draw_items(u: &Ui, first_new: usize) {
    u.files.locations.borrow_mut().sync(
        u.files
            .data
            .borrow()
            .iter()
            .flat_map(|s| s.entries.iter().map(|e| e.path.clone())),
    );

    let children = gtk_container_get_children(u.files.items);
    let mut p = children;
    while !p.is_null() {
        gtk_widget_destroy((*p).data);
        p = (*p).next;
    }
    g_list_free(children);
    let shelf = u.files.data.borrow();
    let paths = shelf.as_ref().map_or(&[][..], |s| s.entries.as_slice());
    u.files.selection.reset(paths);
    let pixel = u.files.style.get() == Skin::Pixel;
    let cassette = u.files.style.get() == Skin::Cassette;
    class(u.files.body, "pixel", pixel);
    class(u.files.body, "cassette", cassette);
    let painted = u.files.style.get() == Skin::VanGogh;
    class(u.files.body, "painted", painted);
    let standard_zone = !pixel && !cassette && !painted;
    gtk_widget_set_visible(u.files.add, standard_zone as Int);
    gtk_widget_set_visible(u.files.empty, (paths.is_empty() && standard_zone) as Int);
    gtk_widget_set_visible(u.files.scroll, (!paths.is_empty()) as Int);
    u.files.chest.display(pixel, paths.is_empty());
    u.files
        .case
        .display(cassette || painted, paths.is_empty(), painted);
    let pending = std::mem::take(&mut *u.files.pending_paint.borrow_mut());
    for (index, entry) in paths.iter().enumerate() {
        let path = &entry.path;
        let remove = button("window-close-symbolic", "Remove from shelf");
        class(remove, "small", true);
        attach_path(remove, path);
        signal!(remove, "clicked", remove_file);
        let b = gtk_button_new();
        class(b, "file", true);
        attach_path(b, path);
        let filename = || {
            let title = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy();
            let label = text_label(&title, "filename");
            gtk_label_set_xalign(label, 0.5);
            gtk_label_set_max_width_chars(label, FILENAME_CHARS);
            gtk_label_set_ellipsize(label, ELLIPSIZE_END);
            label
        };
        let tile = if pixel {
            pixel::tile(path, b, remove, filename(), index >= first_new)
        } else if cassette || painted {
            themed::tile(
                path,
                b,
                remove,
                index >= first_new || pending.contains(path),
                painted,
            )
        } else {
            let tile = gtk_box_new(VERTICAL, 2);
            name(tile, "file-card");
            let top = gtk_box_new(HORIZONTAL, 0);
            gtk_box_pack_end(top, remove, FALSE, FALSE, 0);
            pack(tile, top, false);
            let col = gtk_box_new(VERTICAL, 3);
            pack(col, file_icon(path), false);
            pack(col, filename(), false);
            gtk_container_add(b, col);
            pack(tile, b, false);
            tile
        };
        info(b, &path.to_string_lossy());
        u.files.selection.bind(path, b);
        gtk_drag_source_set(b, PRIMARY_BUTTON_MASK, null_mut(), 0, COPY);
        gtk_drag_source_add_uri_targets(b);
        signal!(b, "drag-data-get", outgoing);
        pack(u.files.items, tile, false);
        gtk_widget_show_all(tile);
    }
    if pixel && !paths.is_empty() {
        pixel::placeholders(u.files.items, paths.len());
    }
}
unsafe extern "C" fn chooser(_: Obj, _: Obj) {
    let Some(u) = ui() else {
        return;
    };
    u.files.dialog.set(true);
    cancel(&u.leave);
    let d = gtk_file_chooser_dialog_new(
        cs(language::text("Add files to shelf")).as_ptr(),
        u.window,
        FILE_OPEN,
        cs(language::text("Cancel")).as_ptr(),
        CANCEL,
        cs(language::text("Add")).as_ptr(),
        ACCEPT,
        null::<i8>(),
    );
    gtk_file_chooser_set_select_multiple(d, TRUE);
    if gtk_dialog_run(d) == ACCEPT {
        let list = gtk_file_chooser_get_filenames(d);
        let mut node = list;
        let mut paths = Vec::new();
        while !node.is_null() {
            let ptr = (*node).data;
            paths.push(PathBuf::from(std::ffi::OsStr::from_bytes(
                CStr::from_ptr(ptr.cast()).to_bytes(),
            )));
            g_free(ptr);
            node = (*node).next;
        }
        g_slist_free(list);
        add_paths(u, paths);
    }
    gtk_widget_destroy(d);
    u.files.dialog.set(false);
}
