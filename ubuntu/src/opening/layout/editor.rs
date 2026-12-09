use super::*;
use crate::language::text;
use std::ptr::null;

pub(super) const TITLE: &str = "Arrange actions…";
const PROMPT: &str = "Drag onto an action to insert or swap. Drop on + to append.";
const FULL: &str = "Column full. Drop onto an action to swap.";
const ERROR: &str = "Could not save the action layout.";
const DIALOG_STATE: &str = "notch-action-editor";
const TARGET: &[u8] = b"application/x-notch-layout-action\0";
const MOVE: Int = 4;
const SAME_APP: UInt = 1;
const MOTION_AND_HIGHLIGHT: Int = 3;
const CENTER_ON_MONITOR: Int = 1;
const MODAL: Int = 1;
const RESET: Int = 1;
const GAP: Int = 5;
const MARGIN: UInt = 10;
const PREVIEW_HEIGHT: Int = 152;
const COMPACT_WIDTH: Int = 480;
const PANEL_WIDTH: Int = 235;
const PANEL_HEIGHT: Int = 120;
const START: Int = 1;
const ICON_SIZE: Int = 16;
const ICONS: [&str; COUNT] = [
    "caffeine-cup-empty-symbolic",
    "alarm-symbolic",
    "input-keyboard-symbolic",
    "system-shutdown-symbolic",
    QR_ICON,
];
const APPEND: &str = "+";

#[repr(C)]
struct Target {
    name: *const i8,
    flags: UInt,
    info: UInt,
}

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_dialog_new_with_buttons(title: Str, parent: Obj, flags: Int, first: Str, ...) -> Obj;
    fn gtk_window_set_position(window: Obj, position: Int);
    fn gtk_dialog_get_content_area(dialog: Obj) -> Obj;
    fn gtk_container_set_border_width(box_: Obj, margin: UInt);
    fn gtk_button_new_with_label(label: Str) -> Obj;
    fn gtk_label_set_line_wrap(w: Obj, wrap: Int);
    fn gtk_drag_get_source_widget(context: Obj) -> Obj;
    fn gtk_widget_get_toplevel(widget: Obj) -> Obj;
}
fn place(
    slots: &Positions,
    action: usize,
    dest: usize,
    before: Option<usize>,
) -> Option<Positions> {
    let (from, index) = locate(slots, action);
    let mut next = slots.clone();
    if before == Some(action) {
        return Some(next);
    }
    next[from].remove(index);
    let target = before.and_then(|a| next[dest].iter().position(|&item| item == a));
    if dest < TOOLBAR && next[dest].len() == SIDE_LIMIT {
        let i = target?;
        let displaced = std::mem::replace(&mut next[dest][i], action);
        next[from].insert(index, displaced);
    } else {
        let position = target.unwrap_or(next[dest].len());
        next[dest].insert(position, action);
    }
    Some(next)
}
struct Editor {
    chips: [Obj; COUNT],
    labels: [Obj; COUNT],
    zones: [Obj; SLOTS.len()],
    ends: [Vec<Obj>; SLOTS.len()],
    slots: RefCell<Positions>,
    note: Obj,
    compact: bool,
}
impl Editor {
    unsafe fn show(&self) {
        for (slot, row) in self.slots.borrow().iter().enumerate() {
            for (index, &a) in row.iter().enumerate() {
                let chip = self.chips[a];
                if gtk_widget_get_parent(chip) != self.zones[slot] {
                    gtk_widget_reparent(chip, self.zones[slot]);
                }
                gtk_widget_set_visible(self.labels[a], (slot == HIDDEN && !self.compact) as Int);
                gtk_box_reorder_child(self.zones[slot], chip, index as Int);
            }
            for (i, &end) in self.ends[slot].iter().enumerate() {
                gtk_widget_set_visible(end, (slot >= TOOLBAR || i + row.len() < SIDE_LIMIT) as Int);
            }
        }
    }
}
unsafe extern "C" fn dropped(widget: Obj, context: Obj, _: Int, _: Int, time: UInt, _: Obj) -> Int {
    let ptr = g_object_get_data(gtk_widget_get_toplevel(widget), cs(DIALOG_STATE).as_ptr());
    let Some(editor) = ptr.cast::<Editor>().as_ref() else {
        return FALSE;
    };
    let source = gtk_drag_get_source_widget(context);
    let Some(a) = editor.chips.iter().position(|&w| w == source) else {
        return FALSE;
    };
    let before = editor.chips.iter().position(|&w| w == widget);
    let dest = before
        .map(|b| locate(&editor.slots.borrow(), b).0)
        .or_else(|| editor.ends.iter().position(|ends| ends.contains(&widget)));
    let Some(dest) = dest else { return FALSE };
    let next = place(&editor.slots.borrow(), a, dest, before);
    gtk_drag_finish(context, next.is_some() as Int, FALSE, time);
    if let Some(slots) = next {
        editor.slots.replace(slots);
        editor.show();
        gtk_label_set_text(editor.note, cs(text(PROMPT)).as_ptr());
    } else {
        gtk_label_set_text(editor.note, cs(text(FULL)).as_ptr());
    }
    TRUE
}
unsafe fn drop_target(widget: Obj, target: Obj) {
    gtk_drag_dest_set(widget, MOTION_AND_HIGHLIGHT, target, 1, MOVE);
    signal!(widget, "drag-drop", dropped);
}
pub(super) unsafe extern "C" fn open(_: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    let layout = &u.opening.layout;
    if layout.editing.replace(true) {
        return;
    }
    let dialog = gtk_dialog_new_with_buttons(
        cs(text(TITLE)).as_ptr(),
        u.window,
        MODAL,
        cs(text("Reset")).as_ptr(),
        RESET,
        cs(text("Cancel")).as_ptr(),
        CANCEL,
        cs(text("Save")).as_ptr(),
        ACCEPT,
        null::<i8>(),
    );
    gtk_window_set_position(dialog, CENTER_ON_MONITOR);
    let body = gtk_dialog_get_content_area(dialog);
    gtk_container_set_border_width(body, MARGIN);
    let note = gtk_label_new(cs(text(PROMPT)).as_ptr());
    gtk_label_set_line_wrap(note, TRUE);
    gtk_label_set_max_width_chars(note, 26);
    let target = Target {
        name: TARGET.as_ptr().cast(),
        flags: SAME_APP,
        info: 0,
    };
    let target = std::ptr::addr_of!(target) as Obj;
    let preview = gtk_box_new(HORIZONTAL, GAP);
    crate::name(preview, "action-preview");
    gtk_widget_set_size_request(preview, -1, PREVIEW_HEIGHT);
    pack(body, preview, true);
    let zones = [
        gtk_box_new(VERTICAL, GAP),
        gtk_box_new(VERTICAL, GAP),
        gtk_box_new(HORIZONTAL, GAP),
        gtk_box_new(HORIZONTAL, GAP),
    ];
    let panel = gtk_box_new(VERTICAL, GAP);
    crate::name(panel, "action-preview-panel");
    gtk_widget_set_size_request(panel, PANEL_WIDTH, PANEL_HEIGHT);
    for child in [zones[LEFT], panel, zones[RIGHT]] {
        gtk_widget_set_valign(child, START);
        pack(preview, child, child == panel);
    }
    let toolbar = gtk_box_new(HORIZONTAL, GAP);
    pack(panel, toolbar, false);
    let spacer = gtk_box_new(HORIZONTAL, 0);
    pack(toolbar, spacer, true);
    pack(toolbar, zones[TOOLBAR], false);
    pack(
        toolbar,
        crate::icon("preferences-system-symbolic", ICON_SIZE),
        false,
    );
    pack(panel, note, true);
    let tray = gtk_label_new(cs(text("Hidden")).as_ptr());
    gtk_label_set_xalign(tray, 0.);
    pack(body, tray, false);
    pack(body, zones[HIDDEN], false);
    let ends = std::array::from_fn(|slot| {
        (0..if slot < TOOLBAR { SIDE_LIMIT } else { 1 })
            .map(|_| {
                let end = gtk_button_new_with_label(cs(APPEND).as_ptr());
                crate::info(end, text(SLOTS[slot]));
                crate::name(end, "action-append");
                pack(zones[slot], end, false);
                drop_target(end, target);
                end
            })
            .collect()
    });
    let labels = ACTIONS.map(|(_, title)| gtk_label_new(cs(text(title)).as_ptr()));
    let chips = std::array::from_fn(|a| {
        let title = ACTIONS[a].1;
        let chip = gtk_button_new();
        crate::info(chip, text(title));
        let contents = gtk_box_new(HORIZONTAL, GAP);
        let image = if a == 0 {
            gtk_label_new(cs(crate::awake::ICON_FALLBACK).as_ptr())
        } else {
            crate::icon(ICONS[a], ICON_SIZE)
        };
        pack(contents, image, true);
        pack(contents, labels[a], false);
        gtk_container_add(chip, contents);
        crate::name(chip, "action-chip");
        pack(zones[HIDDEN], chip, false);
        gtk_drag_source_set(chip, PRIMARY_BUTTON_MASK, target, 1, MOVE);
        drop_target(chip, target);
        chip
    });
    let editor = Editor {
        zones,
        ends,
        chips,
        labels,
        note,
        slots: RefCell::new(layout.slots.borrow().clone()),
        compact: crate::work_width(u) < COMPACT_WIDTH,
    };
    g_object_set_data_full(
        dialog,
        cs(DIALOG_STATE).as_ptr(),
        std::ptr::addr_of!(editor) as Obj,
        None,
    );
    gtk_widget_show_all(body);
    editor.show();
    loop {
        match gtk_dialog_run(dialog) {
            ACCEPT if !layout.save(editor.slots.borrow().clone()) => {
                gtk_label_set_text(note, cs(text(ERROR)).as_ptr())
            }
            RESET => {
                editor.slots.replace(decode(STANDARD).unwrap());
                editor.show();
            }
            _ => break,
        }
    }
    gtk_widget_destroy(dialog);
    layout.editing.set(false);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_column_swaps_at_both_original_positions() {
        let slots = decode("clean quit awake|focus||").unwrap();
        assert!(place(&slots, 1, LEFT, None).is_none());
        let swapped = place(&slots, 1, LEFT, Some(3)).unwrap();
        assert_eq!(encode(&swapped), "clean focus awake|quit||vietQR");
        assert_eq!(
            encode(&place(&swapped, 0, LEFT, Some(2)).unwrap()),
            "awake clean focus|quit||vietQR"
        );
    }
}
