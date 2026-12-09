#[path = "../../shared/live/cli.rs"]
mod command;
#[path = "../../shared/live.rs"]
mod model;
use crate::{gtk::*, language, pack, ui, Tab};
pub(crate) use command::run;
use model::{Activities, Activity};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    ptr::{null, null_mut},
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) const LABEL: &str = "Live activities";
pub(super) const SETTING: &str = "Show live activities";
const PREFERENCE: &str = "live-activities";
const ON: &str = "on";
const OFF: &str = "off";
const COUNT: usize = 6;
const TICK_MS: UInt = 1000;
const STRING_TYPE: &[u8] = b"s\0";
const MAX_PROGRESS: f64 = 100.;
const ROW_GAP: Int = 6;
const OPEN: (Int, Int) = (460, 210);
pub(crate) const ALERT_PREFIX: &str = "live:";
const ALERT_SECONDS: &str = "5";
const START_SECONDS: &str = "4";
const RING_RADIUS: f64 = 9.;
const RING_STROKE: f64 = 1.6;
const GLYPH_CENTER: f64 = 5.;

#[derive(PartialEq)]
pub(crate) struct Wing {
    pub symbol: &'static str,
    pub text: String,
    pub tone: String,
    pub progress: Option<f64>,
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_set_source_rgba(cr: Obj, r: f64, g: f64, b: f64, a: f64);
    fn cairo_set_line_width(cr: Obj, width: f64);
    fn cairo_arc(cr: Obj, x: f64, y: f64, radius: f64, start: f64, end: f64);
    fn cairo_stroke(cr: Obj);
}
pub(crate) unsafe extern "C" fn ring(widget: Obj, cr: Obj, _: Obj) -> Int {
    let Some(u) = ui() else { return FALSE };
    let activities = u.live.model.borrow();
    let Some(a) = activities.primary() else {
        return FALSE;
    };
    let Some(n) = a.progress else { return FALSE };
    let text = CStr::from_ptr(gtk_label_get_text(widget)).to_bytes();
    let symbol = icon(a).as_bytes();
    if !text.starts_with(symbol) {
        return FALSE;
    }
    let width = gtk_widget_get_allocated_width(widget);
    let x = if text == symbol {
        f64::from(width) / 2.
    } else {
        let mut text_width = 0;
        pango_layout_get_pixel_size(gtk_label_get_layout(widget), &mut text_width, null_mut());
        f64::from(width - text_width) / 2. + GLYPH_CENTER
    };
    let y = f64::from(gtk_widget_get_allocated_height(widget)) / 2.;
    let start = -std::f64::consts::FRAC_PI_2;
    let (r, g, b) = match a.tone.as_str() {
        "red" => (1., 0.4, 0.4),
        "green" => (0.4, 0.85, 0.61),
        "yellow" => (0.93, 0.77, 0.42),
        _ => (0.41, 0.70, 1.),
    };
    cairo_set_line_width(cr, RING_STROKE);
    for (alpha, end) in [
        (0.25, std::f64::consts::TAU),
        (1., std::f64::consts::TAU * n / MAX_PROGRESS),
    ] {
        cairo_set_source_rgba(cr, r, g, b, alpha);
        cairo_arc(cr, x, y, RING_RADIUS, start, start + end);
        cairo_stroke(cr);
    }
    FALSE
}

#[link(name = "pango-1.0")]
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_progress_bar_new() -> Obj;
    fn gtk_progress_bar_set_fraction(bar: Obj, value: f64);
    fn gtk_button_new_with_label(text: Str) -> Obj;
    fn gtk_label_get_layout(w: Obj) -> Obj;
    fn pango_layout_get_pixel_size(layout: Obj, width: *mut Int, height: *mut Int);
    fn gtk_label_get_text(w: Obj) -> Str;
    fn gtk_button_set_label(w: Obj, s: Str);
    fn g_variant_get_string(value: Obj, length: *mut usize) -> Str;
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}
pub(super) fn enabled() -> bool {
    crate::shelf::state_file(PREFERENCE)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or(true, |s| s.trim() != OFF)
}
pub(super) unsafe fn set_enabled(on: bool) -> bool {
    if !crate::opening::save_choice(PREFERENCE, if on { ON } else { OFF }) {
        return false;
    }
    if !on {
        if let Some(u) = ui() {
            u.live.apply(json!({"action":"clear"}));
        }
    }
    true
}
fn icon(a: &Activity) -> &'static str {
    if a.ended {
        return if a.tone == "red" { "✕" } else { "✓" };
    }
    match a.icon.as_str() {
        "hammer.fill" => "⚒",
        "terminal.fill" => "›",
        "bag.fill" | "box.truck.fill" => "▣",
        "soccerball" => "⚽",
        "timer" | "clock" => "◷",
        _ => "◉",
    }
}
unsafe fn label() -> Obj {
    let w = gtk_label_new(null());
    gtk_label_set_xalign(w, 0.);
    gtk_label_set_ellipsize(w, ELLIPSIZE_END);
    w
}
struct Row {
    container: Obj,
    open: Obj,
    title: Obj,
    state: Obj,
    value: Obj,
    bar: Obj,
    remove: Obj,
}
pub(super) struct Panel {
    pub widget: Obj,
    pub button: Obj,
    clear: Obj,
    rows: Vec<Row>,
    model: RefCell<Activities>,
    timer: Cell<UInt>,
}
impl Panel {
    pub unsafe fn new(root: Obj, tabs: Obj, app: Obj) -> Self {
        let action = g_simple_action_new(cs(command::ACTION).as_ptr(), STRING_TYPE.as_ptr());
        signal!(action, "activate", receive);
        g_action_map_add_action(app, action);
        g_object_unref(action);
        let button = crate::tab_button(tabs, "view-list-symbolic", LABEL);
        let widget = gtk_box_new(VERTICAL, ROW_GAP);
        crate::name(widget, "live-activities");
        let header = gtk_box_new(HORIZONTAL, ROW_GAP);
        let title = label();
        language::label(title, LABEL);
        pack(header, title, true);
        let clear = gtk_button_new_with_label(cs(language::text("Clear all")).as_ptr());
        signal!(clear, "clicked", clear_all);
        pack(header, clear, false);
        pack(widget, header, false);
        let scroll = gtk_scrolled_window_new(null_mut(), null_mut());
        gtk_scrolled_window_set_policy(scroll, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
        let list = gtk_box_new(VERTICAL, ROW_GAP);
        gtk_container_add(scroll, list);
        pack(widget, scroll, true);
        pack(root, widget, true);
        let rows = (0..COUNT)
            .map(|_| {
                let container = gtk_box_new(HORIZONTAL, ROW_GAP);
                let open = gtk_button_new();
                let column = gtk_box_new(VERTICAL, 0);
                let heading = gtk_box_new(HORIZONTAL, ROW_GAP);
                let title = label();
                let state = label();
                let value = label();
                let bar = gtk_progress_bar_new();
                pack(heading, title, true);
                pack(heading, value, false);
                pack(column, heading, false);
                pack(column, state, false);
                pack(column, bar, false);
                gtk_container_add(open, column);
                pack(container, open, true);
                signal!(open, "clicked", row_action);
                let remove = crate::button("window-close-symbolic", "Remove");
                pack(container, remove, false);
                signal!(remove, "clicked", row_action);
                pack(list, container, false);
                Row {
                    container,
                    open,
                    title,
                    state,
                    value,
                    bar,
                    remove,
                }
            })
            .collect();
        Self {
            widget,
            button,
            clear,
            rows,
            model: RefCell::default(),
            timer: Cell::default(),
        }
    }
    fn active(&self) -> bool {
        self.model.borrow().primary().is_some()
    }
    pub fn size(&self) -> (Int, Int) {
        OPEN
    }
    pub unsafe fn display(&self, on: bool) {
        gtk_widget_set_visible(self.widget, on as Int);
        gtk_widget_set_visible(
            self.button,
            (self.model.borrow().primary().is_some()) as Int,
        );
        if on {
            self.render();
        }
    }
    unsafe fn apply(&self, mut msg: Value) {
        let time = now();
        let action = msg["action"].as_str().unwrap_or_default().to_string();
        let id = msg["id"].as_str().unwrap_or_default().to_string();
        if let Some(code) = msg["exit_code"].as_i64() {
            if msg["state"].is_null() {
                let elapsed = msg["elapsed"].as_f64().unwrap_or_default().max(0.).round();
                msg["value"] = json!(language::text(if code == 0 { "Done" } else { "Failed" }));
                msg["state"] = json!(if code == 0 {
                    format!("{} · {elapsed}s", language::text("Completed"))
                } else {
                    format!("{} {code} · {elapsed}s", language::text("Exit code"))
                });
            }
        }
        if action == "clear" || (action == "end" && msg["dismiss"].as_f64() == Some(0.)) {
            if let Some(u) = ui() {
                u.push
                    .clear_activities((!id.is_empty()).then_some(id.as_str()));
            }
        }
        let was_active = self.active();
        self.model.borrow_mut().sweep(time);
        let fresh = self
            .model
            .borrow()
            .list()
            .iter()
            .find(|a| a.id == id)
            .map_or(true, |a| a.ended && action == "start");
        self.model.borrow_mut().handle(&msg, time);
        self.model.borrow_mut().sweep(time);
        self.render();
        if was_active != self.active() {
            crate::resize_closed();
        }
        if self.timer.get() == 0 && self.active() {
            self.timer.set(g_timeout_add(TICK_MS, tick, null_mut()));
        }
        let notify = match action.as_str() {
            "start" | "update" if fresh => msg["quiet"] != true,
            "start" | "update" => msg["alert"] == true,
            "end" => msg["quiet"] != true,
            _ => false,
        };
        if notify {
            if let Some(a) = self.model.borrow().list().iter().find(|a| a.id == id) {
                if let Some(u) = ui() {
                    let mut args = vec![
                        a.title.clone(),
                        "--id".into(),
                        format!("{ALERT_PREFIX}{}", a.id),
                        "--body".into(),
                        if a.state.is_empty() {
                            a.app.clone()
                        } else {
                            a.state.clone()
                        },
                        "--tone".into(),
                        a.tone.clone(),
                    ];
                    args.extend([
                        "--duration".to_owned(),
                        (if fresh { START_SECONDS } else { ALERT_SECONDS }).to_owned(),
                    ]);
                    if let Some(n) = a.progress {
                        args.extend(["--progress".into(), n.to_string()]);
                    }
                    if !a.open.is_empty() {
                        args.extend(["--open".into(), a.open.clone()]);
                    }
                    u.push.activity(&args);
                }
            }
        }
    }
    unsafe fn render(&self) {
        let Some(u) = ui() else { return };
        let time = now();
        let vi = language::vietnamese();
        let activities = self.model.borrow();
        let primary = activities.primary();
        crate::media::wings::live(primary.map(|a| Wing {
            symbol: icon(a),
            text: a.compact(time, vi),
            tone: a.tone.clone(),
            progress: a.progress,
        }));
        gtk_widget_set_visible(self.button, primary.is_some() as Int);
        if primary.is_none() && u.tab.get() == Tab::Live {
            drop(activities);
            u.tab.set(Tab::Media);
            if u.expanded.get() {
                crate::render_open(u, true);
            }
            return;
        }
        if u.tab.get() != Tab::Live {
            return;
        }
        for (i, row) in self.rows.iter().enumerate() {
            let a = activities.list().iter().rev().nth(i);
            gtk_widget_set_visible(row.container, a.is_some() as Int);
            let Some(a) = a else { continue };
            let title = if a.app.is_empty() {
                a.title.clone()
            } else {
                format!("{} · {}", a.title, a.app)
            };
            gtk_label_set_text(row.title, cs(&format!("{}  {title}", icon(a))).as_ptr());
            gtk_label_set_text(row.state, cs(&a.state).as_ptr());
            gtk_widget_set_visible(row.state, (!a.state.is_empty()) as Int);
            gtk_label_set_text(row.value, cs(&a.compact(time, vi)).as_ptr());
            gtk_widget_set_visible(row.bar, a.progress.is_some() as Int);
            if let Some(n) = a.progress {
                gtk_progress_bar_set_fraction(row.bar, n / MAX_PROGRESS);
            }
            let url = cs(&a.open);
            gtk_widget_set_tooltip_text(
                row.open,
                if a.open.is_empty() {
                    null()
                } else {
                    url.as_ptr()
                },
            );
            for tone in ["red", "green", "yellow", "blue"] {
                crate::shelf_ui::class(row.bar, tone, a.tone == tone);
            }
        }
        gtk_button_set_label(self.clear, cs(language::text("Clear all")).as_ptr());
        gtk_widget_set_visible(self.clear, primary.is_some() as Int);
    }
}
unsafe extern "C" fn row_action(button: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    let Some((index, row)) = u
        .live
        .rows
        .iter()
        .enumerate()
        .find(|(_, r)| r.open == button || r.remove == button)
    else {
        return;
    };
    let selected = u
        .live
        .model
        .borrow()
        .list()
        .iter()
        .rev()
        .nth(index)
        .map(|a| (a.id.clone(), a.open.clone()));
    if let Some((id, url)) = selected {
        if button == row.remove {
            u.live.apply(json!({"action":"clear","id":id}));
        } else if !url.is_empty() {
            g_app_info_launch_default_for_uri(cs(&url).as_ptr(), null_mut(), null_mut());
        }
    }
}
unsafe extern "C" fn clear_all(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        u.live.apply(json!({"action":"clear"}));
    }
}
unsafe extern "C" fn tick(_: Obj) -> Int {
    let Some(u) = ui() else { return FALSE };
    let before = u.live.active();
    u.live.model.borrow_mut().sweep(now());
    u.live.render();
    if before != u.live.active() {
        crate::resize_closed();
    }
    if !u.live.active() {
        u.live.timer.set(0);
        FALSE
    } else {
        TRUE
    }
}
unsafe extern "C" fn receive(_: Obj, value: Obj, _: Obj) {
    if !enabled() {
        return;
    }
    let bytes = CStr::from_ptr(g_variant_get_string(value, null_mut())).to_bytes();
    if let (Some(u), Ok(msg)) = (ui(), serde_json::from_slice(bytes)) {
        u.live.apply(msg);
    }
}
