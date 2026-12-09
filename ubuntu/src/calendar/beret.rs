use super::*;
const WEEKS: usize = 6;
const CELLS: usize = DAYS * WEEKS;
const FULL_DATE: &str = "%A, %e %B %Y";
const DETAIL_DATE: &str = "%A, %e %B";
const STAMP: &str = "stamp-day";
const EN: [&str; DAYS] = ["M", "T", "W", "T", "F", "S", "S"];
const VI: [&str; DAYS] = ["T2", "T3", "T4", "T5", "T6", "T7", "CN"];
const STAMPS: [&str; 20] = [
    "boots",
    "leaf",
    "teapot",
    "hedgehog",
    "acorn",
    "mug",
    "bun",
    "mushroom",
    "boat",
    "lantern",
    "books",
    "fox",
    "kite",
    "apple",
    "scarf",
    "moon",
    "cat",
    "watering-can",
    "house",
    "berries",
];
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_grid_new() -> Obj;
    fn gtk_grid_set_column_homogeneous(grid: Obj, on: Int);
    fn gtk_grid_attach(grid: Obj, child: Obj, x: Int, y: Int, width: Int, height: Int);
    fn gtk_bin_get_child(widget: Obj) -> Obj;
}
pub(super) struct Month {
    root: Obj,
    title: Obj,
    grid: Obj,
    headings: [Obj; DAYS],
    days: [Obj; CELLS],
    date: Cell<i64>,
    pub agenda: Cell<bool>,
}
unsafe fn navigate(update: impl FnOnce(&Month)) {
    if let Some(u) = ui() {
        let p = &u.calendar;
        update(&p.beret);
        p.display(true);
        p.query(true);
    }
}
unsafe extern "C" fn toggle(_: Obj, _: Obj) {
    navigate(|m| m.agenda.set(!m.agenda.get()));
}
unsafe fn shift(delta: i32) {
    navigate(|m| {
        let d = m.selected();
        let next = if m.agenda.get() {
            Some(d.offset(delta))
        } else {
            d.shift_month(delta)
        };
        if let Some(n) = next {
            m.date.set(n.unix());
        }
    });
}
unsafe extern "C" fn back(_: Obj, _: Obj) {
    shift(-1);
}
unsafe extern "C" fn forward(_: Obj, _: Obj) {
    shift(1);
}
unsafe extern "C" fn pick(b: Obj, _: Obj) {
    navigate(|m| {
        let number = g_object_get_data(b, cs(STAMP).as_ptr()) as i32;
        let d = m.selected();
        m.date.set(d.offset(number - d.day()).unix());
        m.agenda.set(true);
    });
}
impl Month {
    pub unsafe fn new(parent: Obj) -> Self {
        let root = gtk_box_new(VERTICAL, 0);
        let bar = gtk_box_new(HORIZONTAL, 1);
        let previous = text_button("‹");
        signal!(previous, "clicked", back);
        language::tooltip(previous, "Previous");
        let title = text_button("");
        name(title, "stamp-title");
        signal!(title, "clicked", toggle);
        let next = text_button("›");
        signal!(next, "clicked", forward);
        language::tooltip(next, "Next");
        pack(bar, previous, false);
        pack(bar, title, true);
        pack(bar, next, false);
        pack(root, bar, false);
        let grid = gtk_grid_new();
        gtk_grid_set_column_homogeneous(grid, TRUE);
        pack(root, grid, true);
        let headings = std::array::from_fn(|i| {
            let w = gtk_label_new(null());
            name(w, "stamp-heading");
            gtk_grid_attach(grid, w, i as Int, 0, 1, 1);
            w
        });
        let days = std::array::from_fn(|i| {
            let b = text_button("");
            name(b, STAMP);
            signal!(b, "clicked", pick);
            gtk_grid_attach(grid, b, (i % DAYS) as Int, (i / DAYS + 1) as Int, 1, 1);
            b
        });
        pack(parent, root, false);
        Self {
            root,
            title,
            grid,
            headings,
            days,
            date: Cell::new(Date::midnight().unix()),
            agenda: Cell::new(false),
        }
    }
    pub fn selected(&self) -> Date {
        Date::at(self.date.get())
    }
    pub unsafe fn display(&self, show: bool) {
        gtk_widget_set_visible(self.root, show as Int);
    }
    pub unsafe fn draw(&self) {
        let d = self.selected();
        let detail = self.agenda.get();
        let title = gtk_bin_get_child(self.title);
        gtk_label_set_text(
            title,
            cs(&d.format(if detail { DETAIL_DATE } else { MONTH })).as_ptr(),
        );
        info(
            self.title,
            if detail {
                language::text("Back to month")
            } else {
                language::text("Show events")
            },
        );
        gtk_widget_set_visible(self.grid, (!detail) as Int);
        if detail {
            return;
        }
        for (heading, name) in
            self.headings
                .iter()
                .zip(if language::vietnamese() { VI } else { EN })
        {
            gtk_label_set_text(*heading, cs(name).as_ptr());
        }
        let first = d.offset(1 - d.day());
        let leading = first.weekday() - 1;
        let today = Date::midnight().unix();
        for (i, b) in self.days.iter().copied().enumerate() {
            let number = i as i32 - leading + 1;
            let date = first.offset(number - 1);
            let valid = number > 0 && date.day() == number;
            gtk_widget_set_visible(b, valid as Int);
            if !valid {
                continue;
            }
            g_object_set_data_full(b, cs(STAMP).as_ptr(), number as Obj, None);
            info(b, &date.format(FULL_DATE));
            let label = gtk_bin_get_child(b);
            gtk_label_set_text(label, cs(&number.to_string()).as_ptr());
            let past = date.unix() <= today;
            let stamp = (number as usize - 1) % STAMPS.len();
            shelf_ui::class(b, "future", !past);
            shelf_ui::class(b, "today", date.unix() == today);
            for (j, mark) in STAMPS.iter().enumerate() {
                shelf_ui::class(b, mark, past && j == stamp);
            }
        }
    }
}
