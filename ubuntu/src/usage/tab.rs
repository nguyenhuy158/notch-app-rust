use super::*;
use crate::{
    language,
    media::{self, skin::Skin},
    name, pack, shelf_ui, ui,
};
use std::ptr::null;
pub(crate) const TITLE: &str = "AI usage";
pub(crate) const SETTING_TITLE: &str = "Show AI usage tab";
pub(crate) const SETTING: &str = "notch/show-ai";
const SUMMARY_WIDTH_CHARS: Int = 34;
const WIDTH: Int = 580;
const NARROW: Int = 475;
const HEIGHT: Int = 190;
const STACKED: Int = 300;
const GAP: Int = 6;
const COLUMN_PAD: Int = 10;
const MODES: [(stats::Mode, &str, &str); 3] = [
    (stats::Mode::Limits, "Quota", "Hạn mức"),
    (stats::Mode::Tokens, "Tokens", "Token"),
    (stats::Mode::Cost, "Cost", "Chi phí"),
];
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_button_new_with_label(text: Str) -> Obj;
    fn gtk_widget_set_halign(w: Obj, align: Int);
    fn gtk_button_set_label(w: Obj, text: Str);
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_label_set_max_width_chars(w: Obj, max: Int);
    fn gtk_label_set_line_wrap(w: Obj, on: Int);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(f: Idle, data: Obj) -> UInt;
}
type Summaries = [Option<stats::model::Summary>; 2];
pub(crate) fn enabled() -> bool {
    crate::shelf::state_file(SETTING)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or(true, |v| v.trim() != OFF)
}
struct Column {
    root: Obj,
    subtitle: Obj,
    rows: Obj,
    values: [Obj; 2],
    gauges: [Obj; 2],
    summary: Obj,
}
pub(crate) struct View {
    pub(crate) button: Obj,
    pub(crate) enabled: Cell<bool>,
    pub(super) widget: Obj,
    body: Obj,
    columns: [Column; 2],
    buttons: [Obj; 3],
    refresh: Obj,
    visible: Cell<bool>,
    installed: Cell<bool>,
    mode: Cell<stats::Mode>,
    summaries: RefCell<Summaries>,
    epoch: Cell<usize>,
    busy: Cell<bool>,
    pending: Cell<bool>,
}
impl View {
    pub(crate) unsafe fn new(tabs: Obj, root: Obj) -> Self {
        let button = crate::tab_button(tabs, "utilities-terminal-symbolic", TITLE);
        let widget = gtk_box_new(VERTICAL, GAP);
        name(widget, "ai-tab");
        pack(root, widget, true);
        let body = gtk_box_new(HORIZONTAL, COLUMN_PAD);
        pack(widget, body, true);
        let columns = ["Claude", "Codex"].map(|source| {
            let root = gtk_box_new(VERTICAL, GAP);
            gtk_widget_set_margin_start(root, COLUMN_PAD);
            gtk_widget_set_margin_end(root, COLUMN_PAD);
            let title = gtk_label_new(cs(source).as_ptr());
            name(title, "ai-brand");
            gtk_label_set_xalign(title, 0.);
            let head = gtk_box_new(HORIZONTAL, GAP);
            pack(head, title, false);
            let subtitle = gtk_label_new(null());
            name(subtitle, "ai-meta");
            gtk_label_set_xalign(subtitle, 1.);
            pack(head, subtitle, true);
            pack(root, head, false);
            let rows = gtk_box_new(HORIZONTAL, GAP);
            pack(root, rows, true);
            let mut gauges = [null_mut(); 2];
            let values = std::array::from_fn(|i| {
                let cell = gtk_box_new(VERTICAL, 0);
                gauges[i] = panel::gauge();
                pack(cell, gauges[i], false);
                let val = gtk_label_new(null());
                pack(cell, val, false);
                gtk_widget_set_valign(cell, crate::ALIGN_CENTER);
                pack(rows, cell, true);
                val
            });
            let summary = gtk_label_new(null());
            gtk_label_set_line_wrap(summary, TRUE);
            gtk_label_set_max_width_chars(summary, SUMMARY_WIDTH_CHARS);
            gtk_label_set_xalign(summary, 0.);
            pack(root, summary, true);
            pack(body, root, true);
            Column {
                root,
                subtitle,
                rows,
                values,
                gauges,
                summary,
            }
        });
        let footer = gtk_box_new(HORIZONTAL, GAP);
        gtk_widget_set_halign(footer, crate::ALIGN_CENTER);
        let buttons = MODES.map(|(_, en, _)| {
            let w = gtk_button_new_with_label(cs(en).as_ptr());
            name(w, "ai-mode");
            pack(footer, w, false);
            signal!(w, "clicked", select);
            w
        });
        let refresh = gtk_button_new();
        gtk_button_set_image(refresh, crate::icon("view-refresh-symbolic", 14));
        language::tooltip(refresh, "Refresh");
        signal!(refresh, "clicked", refresh_clicked);
        pack(footer, refresh, false);
        pack(widget, footer, false);
        Self {
            button,
            enabled: Cell::new(enabled()),
            widget,
            body,
            columns,
            buttons,
            refresh,
            visible: Cell::new(false),
            installed: Cell::new(false),
            mode: Cell::new(stats::Mode::Limits),
            summaries: RefCell::default(),
            epoch: Cell::new(0),
            busy: Cell::new(false),
            pending: Cell::new(false),
        }
    }
    pub(crate) unsafe fn size(&self, width: Int) -> (Int, Int) {
        let stacked = width < NARROW;
        gtk_orientable_set_orientation(self.body, if stacked { VERTICAL } else { HORIZONTAL });
        (width.min(WIDTH), if stacked { STACKED } else { HEIGHT })
    }
    pub(crate) unsafe fn display(&self, on: bool) {
        gtk_widget_set_visible(self.button, self.enabled.get() as Int);
        let popped=super::popover::is_open();
        let on = (on && self.enabled.get()) || popped;
        let prior = self.visible.replace(on);
        gtk_widget_set_visible(self.widget, on as Int);
        shelf_ui::class(self.button, "selected", on);
        if on && !prior {
            self.installed.set(codex::installed());
        }
        if prior != on {
            self.epoch.set(self.epoch.get().wrapping_add(1));
            self.summaries.replace(Default::default());
            codex::embedded(on && self.installed.get() && self.mode.get() == stats::Mode::Limits);
            if on && self.mode.get() != stats::Mode::Limits {
                self.load();
            }
        }
        if on {
            self.draw();
        }
    }
    unsafe fn load(&self) {
        if self.busy.replace(true) {
            self.pending.set(true);
            return;
        }
        let epoch = self.epoch.get();
        let installed = self.installed.get();
        std::thread::spawn(move || {
            let sums = [
                Some(stats::scan(false)),
                installed.then(|| stats::scan(true)),
            ];
            let result = Box::new((epoch, sums));
            unsafe {
                g_idle_add(ready, Box::into_raw(result).cast());
            }
        });
    }
    unsafe fn draw(&self) {
        if !self.visible.get() {
            return;
        }
        let mode = self.mode.get();
        let quota = mode == stats::Mode::Limits;
        let skin = media::current_skin();
        for (class, s) in [
            ("pixel", Skin::Pixel),
            ("cassette", Skin::Cassette),
            ("vangogh", Skin::VanGogh),
            ("beret", Skin::Beret),
        ] {
            shelf_ui::class(self.widget, class, skin == s);
        }
        for (w, (m, en, vi)) in self.buttons.into_iter().zip(MODES) {
            gtk_button_set_label(w, cs(tr(en, vi)).as_ptr());
            shelf_ui::class(w, "selected", m == mode);
        }
        gtk_widget_set_visible(self.refresh, (!quota) as Int);
        for (i, c) in self.columns.iter().enumerate() {
            gtk_widget_set_visible(c.root, (i == 0 || self.installed.get()) as Int);
            let meta = if i == 0 {
                let updated = DATA.with(|s| s.borrow().updated);
                if updated > 0. {
                    panel::local(updated)
                } else {
                    String::new()
                }
            } else {
                codex::snapshot().map_or_else(String::new, |s| {
                    [s.plan, s.updated.map(|at| panel::local(at))]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" · ")
                })
            };
            gtk_widget_set_visible(c.subtitle, (quota && !meta.is_empty()) as Int);
            gtk_label_set_text(c.subtitle, cs(&meta).as_ptr());
            let limits = limits(i);
            let available = limits.iter().any(Option::is_some);
            gtk_widget_set_visible(c.rows, (quota && available) as Int);
            gtk_widget_set_visible(c.summary, (!quota || !available) as Int);
            if quota {
                for (j, (en, vi)) in [("5 hours", "5 giờ"), ("7 days", "7 ngày")]
                    .into_iter()
                    .enumerate()
                {
                    let text = limits[j].map_or_else(
                        || format!("{}\n—", tr(en, vi)),
                        |l| {
                            format!(
                                "{}   {:.0}%\n{}",
                                tr(en, vi),
                                panel::displayed(l.current(time())),
                                reset_text(l.reset, time())
                            )
                        },
                    );
                    gtk_label_set_text(c.values[j], cs(&text).as_ptr());
                    gtk_widget_queue_draw(c.gauges[j]);
                    if let Some(l) = limits[j] {
                        gtk_widget_set_tooltip_text(
                            c.values[j],
                            cs(&format!(
                                "{} {}",
                                tr("Resets", "Đặt lại"),
                                panel::local(l.reset)
                            ))
                            .as_ptr(),
                        );
                    }
                }
                let empty = if i == 0 {
                    tr(
                        "No Claude limits yet. Configure statusLine in Settings.",
                        "Chưa có hạn mức Claude. Cấu hình statusLine trong Cài đặt.",
                    )
                } else {
                    tr(
                        "Send a message in Codex to see limits.",
                        "Gửi một tin nhắn trong Codex để xem hạn mức.",
                    )
                };
                gtk_label_set_text(c.summary, cs(empty).as_ptr());
            } else {
                let (text, note) = stats::describe(mode, self.summaries.borrow()[i].as_ref());
                let text = if note.is_empty() {
                    text
                } else {
                    format!("{text}\n{note}")
                };
                gtk_label_set_text(c.summary, cs(&text).as_ptr());
            }
        }
    }
}
fn reset_text(reset: f64, now: f64) -> String {
    const MINUTE: f64 = 60.;
    const HOUR: u64 = 60;
    const DAY: u64 = 24;
    let minutes = ((reset - now) / MINUTE).ceil().max(0.) as u64;
    if minutes == 0 {
        return tr("Reset", "Đã đặt lại").into();
    }
    let hours = minutes / HOUR;
    let value = if hours >= DAY {
        format!("{}{}", hours / DAY, tr("d", "n"))
    } else if hours > 0 {
        format!("{hours}{}", tr("h", "g"))
    } else {
        format!("{minutes}{}", tr("m", "p"))
    };
    if language::vietnamese() {
        format!("Còn {value}")
    } else {
        format!("{value} left")
    }
}
fn limits(i: usize) -> [Option<store::Limit>; 2] {
    if i == 0 {
        DATA.with(|s| s.borrow().limits)
    } else {
        codex::limits()
    }
}
pub(super) fn gauge_value(w: Obj) -> Option<Option<f64>> {
    let a = &ui()?.ai;
    for (i, c) in a.columns.iter().enumerate() {
        if let Some(j) = c.gauges.iter().position(|&g| g == w) {
            return Some(limits(i)[j].map(|l| l.current(time())));
        }
    }
    None
}
pub(crate) unsafe fn redraw() {
    if let Some(u) = ui() {
        u.ai.draw();
    }
}
unsafe extern "C" fn select(w: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    let a = &u.ai;
    if let Some(i) = a.buttons.iter().position(|&b| b == w) {
        let mode = MODES[i].0;
        let old = a.mode.replace(mode);
        if (old == stats::Mode::Limits) != (mode == stats::Mode::Limits) {
            a.epoch.set(a.epoch.get().wrapping_add(1));
            a.summaries.replace(Default::default());
            codex::embedded(a.installed.get() && mode == stats::Mode::Limits);
            if mode != stats::Mode::Limits {
                a.load();
            }
        }
        a.draw();
    }
}
unsafe extern "C" fn ready(ptr: Obj) -> Int {
    let (epoch, sums) = *Box::from_raw(ptr.cast::<(usize, Summaries)>());
    if let Some(u) = ui() {
        let a = &u.ai;
        a.busy.set(false);
        if a.visible.get() && a.mode.get() != stats::Mode::Limits {
            if a.epoch.get() == epoch {
                a.summaries.replace(sums);
                a.draw();
            }
            if a.pending.replace(false) {
                a.load();
            }
        }
    }
    FALSE
}
unsafe extern "C" fn refresh_clicked(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        u.ai.load();
    }
}
