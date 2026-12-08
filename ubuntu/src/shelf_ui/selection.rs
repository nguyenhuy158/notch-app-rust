use super::*;
use std::collections::HashSet;
const CTRL: UInt = 1 << 2;
const PRIMARY: UInt = 1;
const DOUBLE_CLICK: Int = 5;
const SELECT_ALL: UInt = b'a' as UInt;
const ENTER: UInt = 0xff0d;
const KEYPAD_ENTER: UInt = 0xff8d;
const DELETE: UInt = 0xffff;
const SELECTED: &str = "shelf-selected";
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_get_current_event_time() -> UInt;
    fn gtk_widget_grab_focus(w: Obj);
    fn gtk_window_present_with_time(w: Obj, time: UInt);
    fn gtk_get_current_event_state(state: *mut UInt) -> Int;
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_event_get_event_type(e: Obj) -> Int;
    fn gdk_event_get_button(e: Obj, button: *mut UInt) -> Int;
    fn gdk_event_get_state(e: Obj, state: *mut UInt) -> Int;
}
#[derive(Default)]
pub(super) struct Selection {
    paths: RefCell<HashSet<PathBuf>>,
    buttons: RefCell<Vec<(PathBuf, Obj)>>,
}
impl Selection {
    pub(super) fn reset(&self, entries: &[crate::shelf::Entry]) {
        self.buttons.borrow_mut().clear();
        self.paths
            .borrow_mut()
            .retain(|p| entries.iter().any(|e| e.path == *p));
    }
    pub(super) unsafe fn bind(&self, path: &Path, button: Obj) {
        class(button, SELECTED, self.paths.borrow().contains(path));
        self.buttons.borrow_mut().push((path.to_owned(), button));
        signal!(button, "button-press-event", press);
        signal!(button, "clicked", clicked);
    }
    unsafe fn paint(&self) {
        for (p, b) in self.buttons.borrow().iter() {
            class(*b, SELECTED, self.paths.borrow().contains(p));
        }
    }
    pub(super) fn selected(&self) -> Vec<PathBuf> {
        self.buttons
            .borrow()
            .iter()
            .filter(|(p, _)| self.paths.borrow().contains(p))
            .map(|(p, _)| p.clone())
            .collect()
    }
    pub(super) fn outgoing(&self, p: &Path) -> Vec<PathBuf> {
        if self.paths.borrow().contains(p) {
            self.selected()
        } else {
            vec![p.to_owned()]
        }
    }
}
unsafe extern "C" fn press(w: Obj, e: Obj, _: Obj) -> Int {
    let mut button = 0;
    if gdk_event_get_button(e, &mut button) != FALSE
        && button == PRIMARY
        && gdk_event_get_event_type(e) == DOUBLE_CLICK
    {
        open_file(w, null_mut());
        return TRUE;
    }
    FALSE
}
unsafe extern "C" fn clicked(w: Obj, _: Obj) {
    let (Some(u), Some(p)) = (ui(), file_path(w)) else {
        return;
    };
    gtk_window_present_with_time(u.window, gtk_get_current_event_time());
    gtk_widget_grab_focus(w);
    let selection = &u.files.selection;
    let mut mods = 0;
    gtk_get_current_event_state(&mut mods);
    {
        let mut paths = selection.paths.borrow_mut();
        if mods & CTRL != 0 {
            if !paths.remove(p) {
                paths.insert(p.clone());
            }
        } else {
            paths.clear();
            paths.insert(p.clone());
        }
    }
    selection.paint();
}
pub(crate) unsafe fn key(u: &Ui, event: Obj, code: UInt) -> bool {
    if !u.files.visible.get() {
        return false;
    }
    let s = &u.files.selection;
    let mut mods = 0;
    gdk_event_get_state(event, &mut mods);
    match code {
        preview::SPACE if !s.paths.borrow().is_empty() => {
            preview::show(u);
            true
        }
        SELECT_ALL if mods & CTRL != 0 => {
            *s.paths.borrow_mut() = s.buttons.borrow().iter().map(|(p, _)| p.clone()).collect();
            s.paint();
            true
        }
        DELETE if !s.paths.borrow().is_empty() => {
            let result = u
                .files
                .data
                .borrow_mut()
                .as_mut()
                .map(|shelf| shelf.remove_paths(&s.paths.borrow()));
            if matches!(result, Some(Ok(()))) {
                draw_files(u);
                schedule_expiry(u);
            } else {
                notice(u, "Could not remove the selected shelf entries.");
            }
            true
        }
        ENTER | KEYPAD_ENTER if s.paths.borrow().len() == 1 => {
            if let Some((_, b)) = s
                .buttons
                .borrow()
                .iter()
                .find(|(p, _)| s.paths.borrow().contains(p))
            {
                open_file(*b, null_mut());
            }
            true
        }
        _ => false,
    }
}
