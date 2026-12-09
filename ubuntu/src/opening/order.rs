use super::*;

const FILE: &str = "notch/tab-order";
const TABS: [(&str, &str); 8] = [
    ("media", "Music"),
    ("files", "File shelf"),
    ("mirror", "Mirror"),
    ("sound", "Sound"),
    ("system", "System"),
    ("calendar", "Calendar"),
    ("ai",crate::usage::tab::TITLE),
    ("projects",crate::projects::TITLE),
];
pub(super) const COUNT: usize = TABS.len();
const MODAL: Int = 1;
const CENTER_ON_MONITOR: Int = 1;
const EDITOR_MARGIN: UInt = 8;
const RESET: Int = 1;
const LEFT: Int = 2;
const RIGHT: Int = 3;
const PROMPT: &str = "Drag the tabs, or select one and use Move left or Move right.";

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_box_reorder_child(container: Obj, child: Obj, position: Int);
    fn gtk_dialog_new_with_buttons(title: Str, parent: Obj, flags: Int, first: Str, ...) -> Obj;
    fn gtk_window_set_position(window: Obj, position: Int);
    fn gtk_container_set_border_width(container: Obj, width: UInt);
    fn gtk_dialog_get_content_area(dialog: Obj) -> Obj;
    fn gtk_notebook_new() -> Obj;
    fn gtk_notebook_append_page(book: Obj, page: Obj, label: Obj) -> Int;
    fn gtk_notebook_set_tab_reorderable(book: Obj, page: Obj, on: Int);
    fn gtk_notebook_get_nth_page(book: Obj, slot: Int) -> Obj;
    fn gtk_notebook_get_current_page(book: Obj) -> Int;
    fn gtk_notebook_reorder_child(book: Obj, page: Obj, slot: Int);
}

fn normalize(saved: &str) -> [usize; COUNT] {
    let mut result = Vec::with_capacity(COUNT);
    let known = saved
        .split_whitespace()
        .filter_map(|key| TABS.iter().position(|(id, _)| *id == key));
    for index in known.chain(0..COUNT) {
        if !result.contains(&index) {
            result.push(index);
        }
    }
    result.try_into().unwrap()
}

pub(super) struct Order {
    navigation: Obj,
    buttons: [Obj; COUNT],
    slots: Cell<[usize; COUNT]>,
}
impl Order {
    pub(super) unsafe fn new(navigation: Obj, buttons: [Obj; COUNT]) -> Self {
        let saved = state_file(FILE)
            .ok()
            .and_then(|p| fs::read_to_string(p).ok())
            .unwrap_or_default();
        let order = Self {
            navigation,
            buttons,
            slots: Cell::new(normalize(&saved)),
        };
        order.apply(order.slots.get());
        order
    }
    unsafe fn apply(&self, slots: [usize; COUNT]) {
        for (pos, index) in slots.into_iter().enumerate() {
            gtk_box_reorder_child(self.navigation, self.buttons[index], pos as Int);
        }
        self.slots.set(slots);
    }
}
pub(super) unsafe extern "C" fn edit(_: Obj, _: Obj) {
    let Some(u) = ui() else {
        return;
    };
    let order = &u.opening.order;
    let dialog = gtk_dialog_new_with_buttons(
        cs(language::text("Tab order")).as_ptr(),
        u.window,
        MODAL,
        cs(language::text("Restore defaults")).as_ptr(),
        RESET,
        cs(language::text("Move left")).as_ptr(),
        LEFT,
        cs(language::text("Move right")).as_ptr(),
        RIGHT,
        cs(language::text("Cancel")).as_ptr(),
        CANCEL,
        cs(language::text("Save")).as_ptr(),
        ACCEPT,
        std::ptr::null::<std::ffi::c_char>(),
    );
    gtk_window_set_position(dialog, CENTER_ON_MONITOR);
    let body = gtk_dialog_get_content_area(dialog);
    gtk_container_set_border_width(body, EDITOR_MARGIN);
    let note = gtk_label_new(cs(language::text(PROMPT)).as_ptr());
    let book = gtk_notebook_new();
    pack(body, note, false);
    pack(body, book, true);
    let pages = TABS.map(|(_, name)| {
        let page = gtk_box_new(VERTICAL, 0);
        gtk_notebook_append_page(book, page, gtk_label_new(cs(language::text(name)).as_ptr()));
        gtk_notebook_set_tab_reorderable(book, page, TRUE);
        page
    });
    for (position, index) in order.slots.get().into_iter().enumerate() {
        gtk_notebook_reorder_child(book, pages[index], position as Int);
    }
    gtk_widget_show_all(body);
    loop {
        match gtk_dialog_run(dialog) {
            direction @ (LEFT | RIGHT) => {
                let pos = gtk_notebook_get_current_page(book);
                let next = if direction == LEFT { pos - 1 } else { pos + 1 };
                if (0..COUNT as Int).contains(&next) {
                    gtk_notebook_reorder_child(book, gtk_notebook_get_nth_page(book, pos), next);
                }
            }
            RESET => {
                for (index, page) in pages.into_iter().enumerate() {
                    gtk_notebook_reorder_child(book, page, index as Int);
                }
            }
            ACCEPT => {
                let slots = std::array::from_fn(|i| {
                    pages
                        .iter()
                        .position(|&p| p == gtk_notebook_get_nth_page(book, i as Int))
                        .unwrap()
                });
                let value = slots.map(|i| TABS[i].0).join(" ");
                if save_choice(FILE, &value) {
                    order.apply(slots);
                    break;
                }
                gtk_label_set_text(
                    note,
                    cs(language::text("Could not save the tab order.")).as_ptr(),
                );
            }
            _ => break,
        }
    }
    gtk_widget_destroy(dialog);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignores_unknown_and_duplicate_keys_and_appends_new_tabs() {
        assert_eq!(
            normalize("calendar unknown files calendar"),
            [5, 1, 0, 2, 3, 4, 6, 7]
        );
    }
}
