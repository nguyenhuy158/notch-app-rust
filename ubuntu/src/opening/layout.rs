mod editor;
use super::*;
use crate::{button, centered, mirror, Ui};
use std::cell::RefCell;

const FILE: &str = "notch/action-layout";
const QR_ICON: &str = "view-grid-symbolic";
const QR_LABEL: &str = "Bank QR";
const ACTIONS: [(&str, &str); 5] = [
    ("awake", "Keep awake"),
    ("focus", "Focus timer"),
    ("clean", "Clean keyboard"),
    ("quit", "Quit"),
    ("vietQR", QR_LABEL),
];
const COUNT: usize = ACTIONS.len();
const LEFT: usize = 0;
const RIGHT: usize = 1;
const TOOLBAR: usize = 2;
const HIDDEN: usize = 3;
const SLOTS: [&str; 4] = ["Left column", "Right column", "Toolbar", "Hidden"];
const STANDARD: &str = "|focus|awake|clean quit";
const SIDE_LIMIT: usize = 3;
const ORB: Int = 30;
const GAP: Int = 10;
const TOP: Int = 4;
const ROW_GAP: Int = 8;
const POPUP: Int = 1;
const EARLIER: usize = SLOTS.len();
const LATER: usize = EARLIER + 1;
const COMMANDS: usize = LATER + 1;
const COMMAND_LABELS: [&str; COMMANDS] = [
    SLOTS[LEFT],
    SLOTS[RIGHT],
    SLOTS[TOOLBAR],
    SLOTS[HIDDEN],
    "Move earlier",
    "Move later",
];
const ORB_CLASS: &str = "action-orb";
const ACTIVE: &str = "✓ ";
const DELIMITER: char = '|';
type Positions = [Vec<usize>; SLOTS.len()];

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_window_new(kind: Int) -> Obj;
    fn gtk_widget_get_parent(widget: Obj) -> Obj;
    fn gtk_widget_reparent(widget: Obj, parent: Obj);
    fn gtk_widget_set_no_show_all(widget: Obj, manual: Int);
    fn gtk_widget_set_sensitive(widget: Obj, enabled: Int);
    fn gtk_box_reorder_child(container: Obj, child: Obj, index: Int);
    fn gtk_menu_item_set_label(widget: Obj, title: Str);
    fn gtk_widget_shape_combine_region(widget: Obj, region: Obj);
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_region_create() -> Obj;
    fn cairo_region_union_rectangle(region: Obj, rect: *const Rectangle) -> Int;
    fn cairo_region_destroy(region: Obj);
}
fn decode(value: &str) -> Option<Positions> {
    let mut slots: Positions = Default::default();
    let mut seen = [false; COUNT];
    let parts: Vec<_> = value.split(DELIMITER).collect();
    if parts.len() != SLOTS.len() {
        return None;
    }
    for (slot, text) in parts.into_iter().enumerate() {
        for id in text.split_whitespace() {
            let Some(a) = ACTIONS.iter().position(|&(key, _)| key == id) else {
                continue;
            };
            if seen[a] {
                continue;
            }
            seen[a] = true;
            let destination = if slot < TOOLBAR && slots[slot].len() == SIDE_LIMIT {
                HIDDEN
            } else {
                slot
            };
            slots[destination].push(a);
        }
    }
    for (a, present) in seen.into_iter().enumerate() {
        if !present {
            slots[HIDDEN].push(a);
        }
    }
    Some(slots)
}
fn encode(slots: &Positions) -> String {
    slots
        .iter()
        .map(|items| {
            items
                .iter()
                .map(|&a| ACTIONS[a].0)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join(&DELIMITER.to_string())
}
fn locate(slots: &Positions, a: usize) -> (usize, usize) {
    slots
        .iter()
        .enumerate()
        .find_map(|(slot, items)| {
            items
                .iter()
                .position(|&item| item == a)
                .map(|index| (slot, index))
        })
        .unwrap()
}
fn moved(slots: &Positions, a: usize, destination: usize) -> Option<Positions> {
    let (from, i) = locate(slots, a);
    let mut next = slots.clone();
    match destination {
        EARLIER if i > 0 => next[from].swap(i, i - 1),
        LATER if i + 1 < next[from].len() => next[from].swap(i, i + 1),
        dest if dest < SLOTS.len()
            && dest != from
            && (dest >= TOOLBAR || next[dest].len() < SIDE_LIMIT) =>
        {
            next[from].remove(i);
            next[dest].push(a);
        }
        _ => return None,
    }
    Some(next)
}
unsafe fn entry(menu: Obj, title: &'static str) -> Obj {
    let item = gtk_menu_item_new_with_label(cs(title).as_ptr());
    language::menu(item, title);
    gtk_menu_shell_append(menu, item);
    gtk_widget_show(item);
    item
}
unsafe fn submenu(parent: Obj, title: &'static str) -> Obj {
    let item = entry(parent, title);
    let menu = gtk_menu_new();
    gtk_menu_item_set_submenu(item, menu);
    menu
}
pub(crate) struct Layout {
    tools: Obj,
    buttons: [Obj; COUNT],
    windows: [Obj; COUNT],
    rows: [[Obj; COMMANDS]; COUNT],
    slots: RefCell<Positions>,
    pub(super) editing: Cell<bool>,
    compact: Cell<bool>,
    theme: Cell<Option<crate::media::skin::Skin>>,
}
impl Layout {
    pub(super) unsafe fn new(tools: Obj, menu: Obj, existing: [Obj; 2]) -> Self {
        let clean = button("input-keyboard-symbolic", ACTIONS[2].1);
        let quit = button("system-shutdown-symbolic", ACTIONS[3].1);
        language::tooltip(clean, ACTIONS[2].1);
        language::tooltip(quit, ACTIONS[3].1);
        signal!(clean, "clicked", crate::cleaner::choose);
        signal!(quit, "clicked", crate::quit);
        let qr = button(QR_ICON, QR_LABEL);
        language::tooltip(qr, QR_LABEL);
        signal!(qr, "clicked", crate::vietqr::show);
        for b in [clean, quit, qr] {
            pack(tools, b, false);
        }
        let buttons = [existing[0], existing[1], clean, quit, qr];
        let editor = submenu(menu, "Action layout");
        let rows = ACTIONS.map(|(_, title)| {
            let menu = submenu(editor, title);
            COMMAND_LABELS.map(|label| {
                let item = entry(menu, label);
                signal!(item, "activate", choose);
                item
            })
        });
        let arrange = entry(editor, editor::TITLE);
        signal!(arrange, "activate", editor::open);
        let reset = entry(editor, "Restore defaults");
        signal!(reset, "activate", reset_layout);
        let windows = ACTIONS.map(|(_, title)| {
            let w = gtk_window_new(POPUP);
            gtk_window_set_title(w, cs(&format!("Notch action - {title}")).as_ptr());
            gtk_widget_set_size_request(w, ORB, ORB);
            let motion = gtk_event_controller_motion_new(w);
            signal!(motion, "leave", crate::left);
            g_object_set_data_full(
                w,
                cs("action-motion").as_ptr(),
                motion,
                Some(g_object_unref),
            );
            w
        });
        let saved = state_file(FILE)
            .ok()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| decode(&s))
            .unwrap_or_else(|| decode(STANDARD).unwrap());
        let layout = Self {
            tools,
            buttons,
            windows,
            rows,
            slots: RefCell::new(saved),
            editing: Cell::new(false),
            compact: Cell::new(false),
            theme: Cell::new(None),
        };
        layout.apply();
        layout
    }
    unsafe fn apply(&self) {
        let slots = self.slots.borrow();
        let mut toolbar_index = 0;
        for (slot, items) in slots.iter().enumerate() {
            for &a in items {
                let b = self.buttons[a];
                let external = slot < TOOLBAR && !self.compact.get();
                let parent = if external {
                    self.windows[a]
                } else {
                    self.tools
                };
                if gtk_widget_get_parent(b) != parent {
                    gtk_widget_reparent(b, parent);
                }
                gtk_widget_set_no_show_all(b, TRUE);
                gtk_widget_set_visible(b, (slot != HIDDEN) as Int);
                if !external {
                    gtk_widget_hide(self.windows[a]);
                }
                if !external && slot != HIDDEN {
                    gtk_box_reorder_child(self.tools, b, toolbar_index);
                    toolbar_index += 1;
                }
                crate::shelf_ui::class(b, ORB_CLASS, external);
                if external {
                    gtk_widget_set_size_request(b, ORB, ORB);
                } else {
                    gtk_widget_set_size_request(b, -1, -1);
                }
            }
        }
        self.refresh_labels();
    }
    pub(super) unsafe fn refresh_labels(&self) {
        let slots = self.slots.borrow();
        for (slot, actions) in slots.iter().enumerate() {
            for &action in actions {
                for (j, &item) in self.rows[action].iter().enumerate() {
                    if let Some(key) = SLOTS.get(j) {
                        let title = language::text(key);
                        let label = if j == slot { format!("{ACTIVE}{title}") } else { title.into() };
                        gtk_menu_item_set_label(item, cs(&label).as_ptr());
                    }
                    gtk_widget_set_sensitive(item, moved(&slots, action, j).is_some() as Int);
                }
            }
        }
    }
    pub(crate) unsafe fn theme(&self) {
        use crate::media::skin::Skin;
        let skin = crate::media::current_skin();
        if self.theme.replace(Some(skin)) == Some(skin) {
            return;
        }
        let region = cairo_region_create();
        let radius = f64::from(ORB) / 2.;
        for y in 0..ORB {
            let dy = f64::from(y) + 0.5 - radius;
            let inset = (radius - (radius * radius - dy * dy).sqrt()).round() as Int;
            cairo_region_union_rectangle(
                region,
                &Rectangle {
                    x: inset,
                    y,
                    width: ORB - 2 * inset,
                    height: 1,
                },
            );
        }

        for w in self.windows {
            gtk_widget_shape_combine_region(
                w,
                if skin == Skin::Pixel {
                    null_mut()
                } else {
                    region
                },
            );
            crate::name(
                w,
                match skin {
                    Skin::Standard => "orb-standard",
                    Skin::Pixel => "orb-pixel",
                    Skin::Cassette => "orb-cassette",
                    Skin::VanGogh => "orb-vangogh",
                    Skin::Beret => "orb-beret",
                },
            );
        }
        cairo_region_destroy(region);
    }
    pub(crate) unsafe fn position(&self, u: &Ui, screen: Rectangle) {
        let width = u.width.get();
        let (x, y) = centered(screen, width);
        let compact = (screen.width - u.motion.get().to.0) / 2 < ORB + GAP;
        if self.compact.replace(compact) != compact {
            self.apply();
        }
        let slots = self.slots.borrow();
        for slot in [LEFT, RIGHT] {
            let items = &slots[slot];
            for (i, &a) in items.iter().enumerate() {
                let w = self.windows[a];
                let show = u.expanded.get() && !compact && !u.cleaner.showing();
                if show {
                    gtk_window_move(
                        w,
                        if slot == LEFT {
                            x - ORB - GAP
                        } else {
                            x + width + GAP
                        },
                        y + TOP + i as Int * (ORB + ROW_GAP),
                    );
                }
                gtk_widget_set_visible(w, show as Int);
            }
        }
    }
    pub(crate) unsafe fn use_toolbar(&self) {
        if !self.compact.replace(true) {
            self.apply();
        }
    }
    pub(crate) unsafe fn hovered(&self) -> bool {
        self.windows
            .iter()
            .any(|&w| gtk_widget_get_visible(w) != FALSE && mirror::pointer_in_window(w))
    }
    unsafe fn save(&self, slots: Positions) -> bool {
        if save_choice(FILE, &encode(&slots)) {
            self.slots.replace(slots);
            self.apply();
            if let Some(u) = ui() {
                crate::adjust_x(u);
            }
            true
        } else {
            eprintln!("Could not save the action layout");
            false
        }
    }
}
unsafe extern "C" fn reset_layout(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        u.opening.layout.save(decode(STANDARD).unwrap());
    }
}
unsafe extern "C" fn choose(widget: Obj, _: Obj) {
    if let Some(u) = ui() {
        let layout = &u.opening.layout;
        for (a, row) in layout.rows.iter().enumerate() {
            if let Some(command) = row.iter().position(|&w| w == widget) {
                let next = moved(&layout.slots.borrow(), a, command);
                if let Some(slots) = next {
                    layout.save(slots);
                }
                break;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restores_unique_actions_and_caps_columns() {
        let slots = decode("quit awake focus clean|focus bogus||").unwrap();
        assert_eq!(encode(&slots), "quit awake focus|||clean vietQR");
        assert!(moved(&slots, 2, LEFT).is_none());
        let next = moved(&slots, 2, RIGHT).unwrap();
        assert_eq!(
            encode(&moved(&next, 0, EARLIER).unwrap()),
            "awake quit focus|clean||vietQR"
        );
        assert_eq!(decode(&encode(&next)), Some(next));
        assert!(decode("damaged").is_none());
    }
}
