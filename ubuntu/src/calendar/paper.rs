use super::*;

const OVER_DOWN: Int = 9;
const STILL: Int = 0;
const TURN_MS: UInt = 550;
const WEEKDAY: &str = "%A";

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_stack_new() -> Obj;
    fn gtk_stack_set_transition_type(stack: Obj, kind: Int);
    fn gtk_stack_set_transition_duration(stack: Obj, duration: UInt);
    fn gtk_stack_set_homogeneous(stack: Obj, same: Int);
    fn gtk_stack_set_visible_child(stack: Obj, child: Obj);
}

struct Page {
    root: Obj,
    date: Obj,
    weekday: Obj,
    today: Obj,
    rows: Obj,
}
impl Page {
    unsafe fn new(stack: Obj) -> Self {
        let root = gtk_box_new(VERTICAL, 0);
        name(root, "paper-sheet");
        let line = gtk_box_new(HORIZONTAL, 5);
        let date = label("", "paper-number");
        pack(line, date, false);
        let weekday = label("", "paper-weekday");
        pack(line, weekday, true);
        let today = label("today", "paper-today");
        language::label(today, "today");
        pack(line, today, false);
        pack(root, line, false);
        let scroll = gtk_scrolled_window_new(null_mut(), null_mut());
        gtk_scrolled_window_set_policy(scroll, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
        let rows = gtk_box_new(VERTICAL, 1);
        gtk_container_add(scroll, rows);
        pack(root, scroll, true);
        gtk_container_add(stack, root);
        Self {
            root,
            date,
            weekday,
            today,
            rows,
        }
    }
}
pub(super) struct Sheet {
    stack: Obj,
    pages: [Page; 2],
    active: Cell<usize>,
    date: Cell<Option<i64>>,
}
impl Sheet {
    pub(super) unsafe fn new(parent: Obj) -> Self {
        let stack = gtk_stack_new();
        gtk_stack_set_homogeneous(stack, FALSE);
        gtk_stack_set_transition_duration(stack, TURN_MS);
        let pages = [Page::new(stack), Page::new(stack)];
        pack(parent, stack, true);
        Self {
            stack,
            pages,
            active: Cell::new(0),
            date: Cell::new(None),
        }
    }
    pub(super) unsafe fn display(&self, on: bool) {
        gtk_widget_set_visible(self.stack, on as i32);
        if !on {
            self.date.set(None);
        }
    }
    pub(super) unsafe fn page(&self, day: &Date, today: bool) -> Obj {
        let last = self.date.replace(Some(day.unix()));
        if last.is_some_and(|t| t != day.unix()) {
            self.active.set(1 - self.active.get());
        }
        let current = &self.pages[self.active.get()];
        gtk_stack_set_transition_type(self.stack, if last.is_some() { OVER_DOWN } else { STILL });
        gtk_label_set_text(current.date, cs(&day.format(NUMBER_FORMAT)).as_ptr());
        gtk_label_set_text(current.weekday, cs(&day.format(WEEKDAY)).as_ptr());
        gtk_widget_set_visible(current.today, today as i32);
        gtk_stack_set_visible_child(self.stack, current.root);
        current.rows
    }
}
