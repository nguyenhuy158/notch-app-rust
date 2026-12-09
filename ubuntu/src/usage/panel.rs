use super::*;
use std::ffi::CStr;
use std::ptr::null;

const PAD: UInt = 16;
const SPACING: Int = 8;
const CLOSE: Int = -7;
const DIAMETER: Int = 18;
const STROKE: f64 = 2.5;
const START: f64 = -std::f64::consts::FRAC_PI_2;
const ORANGE: f64 = 70.;
const RED: f64 = 90.;
const NAMES: [(&str, &str); 2] = [
    ("5-hour limit", "Giới hạn 5 giờ"),
    ("Weekly limit", "Giới hạn tuần"),
];
const OPTIONS: [(&str, &str); 3] = [
    ("Bar gauge", "Dạng thanh"),
    ("Show remaining", "Hiển thị phần còn lại"),
    ("Notify when a limit resets", "Báo khi hạn mức đặt lại"),
];
const DATE_FORMAT: &str = "%x %H:%M";
const COMMAND: &str = "/usr/bin/notch --statusline";
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_dialog_new() -> Obj;
    fn gtk_dialog_get_content_area(d: Obj) -> Obj;
    fn gtk_dialog_add_button(d: Obj, label: Str, id: Int) -> Obj;
    fn gtk_container_set_border_width(w: Obj, width: UInt);
    fn gtk_button_new_with_label(text: Str) -> Obj;
    fn gtk_radio_button_new_with_label_from_widget(group: Obj, label: Str) -> Obj;
    fn gtk_toggle_button_set_mode(w: Obj, draw_indicator: Int);
    fn gtk_check_button_new_with_label(text: Str) -> Obj;
    fn gtk_toggle_button_get_active(w: Obj) -> Int;
    fn gtk_toggle_button_set_active(w: Obj, on: Int);
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_clipboard_get(atom: Obj) -> Obj;
    fn gtk_clipboard_set_text(c: Obj, text: Str, len: Int);
    fn gtk_clipboard_store(c: Obj);
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_atom_intern_static_string(s: Str) -> Obj;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_date_time_new_from_unix_local(at: i64) -> Obj;
    fn g_date_time_format(d: Obj, format: Str) -> *mut std::ffi::c_char;
    fn g_date_time_unref(d: Obj);
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_set_source_rgb(c: Obj, r: f64, g: f64, b: f64);
    fn cairo_set_line_width(c: Obj, w: f64);
    fn cairo_arc(c: Obj, x: f64, y: f64, r: f64, start: f64, end: f64);
    fn cairo_move_to(c: Obj, x: f64, y: f64);
    fn cairo_line_to(c: Obj, x: f64, y: f64);
    fn cairo_stroke(c: Obj);
}
#[derive(Copy, Clone)]
struct Panel {
    window: Obj,
    details: Obj,
    copy: Obj,
    quota: Obj,
    stats: Obj,
    totals: Obj,
    note: Obj,
    modes: [Obj; 3],
    hint: Obj,
    labels: [Obj; 2],
    gauges: [Obj; 2],
    boxes: [Obj; 3],
}
thread_local! {static PANEL:Cell<Option<Panel>>=const{Cell::new(None)};}
pub(super) unsafe fn local(reset: f64) -> String {
    let d = g_date_time_new_from_unix_local(reset as i64);
    if d.is_null() {
        return String::new();
    }
    let raw = g_date_time_format(d, cs(DATE_FORMAT).as_ptr());
    g_date_time_unref(d);
    if raw.is_null() {
        return String::new();
    }
    let s = CStr::from_ptr(raw).to_string_lossy().into_owned();
    g_free(raw.cast());
    s
}
pub(super) fn displayed(used: f64) -> f64 {
    if options()[1] {
        FULL - used
    } else {
        used
    }
}
unsafe extern "C" fn draw(widget: Obj, cr: Obj, _: Obj) -> Int {
    let data = selected_limits();
    let used = if let Some(i) = PANEL
        .get()
        .and_then(|p| p.gauges.iter().position(|&g| g == widget))
    {
        data[i].map(|v| v.current(time()))
    } else if let Some(v)=super::tab::gauge_value(widget){v}
    else {value()};
    let Some(used) = used else { return FALSE };
    let center = (
        gtk_widget_get_allocated_width(widget) as f64 / 2.,
        gtk_widget_get_allocated_height(widget) as f64 / 2.,
    );
    let radius = (DIAMETER as f64 - STROKE) / 2.;
    let path = |part: f64| {
        if options()[0] {
            cairo_move_to(cr, center.0 - radius, center.1);
            cairo_line_to(cr, center.0 - radius + 2. * radius * part, center.1);
        } else {
            cairo_arc(
                cr,
                center.0,
                center.1,
                radius,
                START,
                START + std::f64::consts::TAU * part,
            );
        }
        cairo_stroke(cr);
    };
    cairo_set_line_width(cr, STROKE);
    cairo_set_source_rgb(cr, 0.34, 0.34, 0.34);
    path(1.);
    let (r, g, b) = if used >= RED {
        (1., 0.32, 0.28)
    } else if used >= ORANGE {
        (1., 0.67, 0.18)
    } else {
        (0.32, 0.8, 0.53)
    };
    cairo_set_source_rgb(cr, r, g, b);
    path(displayed(used) / FULL);
    FALSE
}
pub(crate) unsafe fn gauge() -> Obj {
    let w = gtk_drawing_area_new();
    gtk_widget_set_size_request(w, DIAMETER, DIAMETER);
    signal!(w, "draw", draw);
    crate::language::tooltip(w, TITLE);
    w
}
fn selected_limits() -> [Option<store::Limit>; 2] {
    if stats::codex_source() {
        codex::limits()
    } else {
        DATA.with(|d| d.borrow().limits)
    }
}
pub(super) unsafe fn refresh() {
    super::tab::redraw();
    let Some(p) = PANEL.get() else { return };
    let limits = selected_limits();
    let showing_codex = stats::codex_source();
    let quotas = stats::mode() == stats::Mode::Limits;
    gtk_widget_set_visible(p.quota, quotas as Int);
    gtk_widget_set_visible(p.stats, (!quotas) as Int);
    let title = if showing_codex {
        tr("Codex usage", "Mức dùng Codex")
    } else {
        crate::language::text(TITLE)
    };
    gtk_window_set_title(p.window, cs(title).as_ptr());
    if !quotas {
        let (totals, note) = stats::text();
        gtk_label_set_text(p.totals, cs(&totals).as_ptr());
        gtk_label_set_text(p.note, cs(&note).as_ptr());
        gtk_widget_set_visible(p.note, (!note.is_empty()) as Int);
        return;
    }
    let hint = if showing_codex {
        tr(
            "No data yet. Send a message in Codex.",
            "Chưa có dữ liệu. Hãy gửi một tin nhắn trong Codex.",
        )
    } else {
        tr(
            "Add the copied statusLine entry to Claude Code settings.",
            "Thêm cấu hình statusLine đã chép vào cài đặt Claude Code.",
        )
    };
    gtk_label_set_text(p.hint, cs(hint).as_ptr());
    for w in [p.copy, p.boxes[2]] {
        gtk_widget_set_visible(w, (!showing_codex) as Int);
    }
    let mut parts = Vec::new();
    if let Some(s) = codex::snapshot() {
        if let Some(plan) = s.plan {
            parts.push(format!("{}  {plan}", tr("Plan", "Gói")));
        }
        if let Some(at) = s.updated {
            parts.push(format!(
                "{}  {}",
                tr("Written by Codex", "Codex ghi lúc"),
                local(at)
            ));
        }
    }
    gtk_label_set_text(p.details, cs(&parts.join(" · ")).as_ptr());
    gtk_widget_set_visible(p.details, (showing_codex && !parts.is_empty()) as Int);
    gtk_widget_set_visible(p.hint, limits.iter().all(Option::is_none) as Int);
    for (i, (en, vi)) in NAMES.iter().enumerate() {
        let title = tr(en, vi);
        let text = limits[i].map_or_else(
            || format!("{title}   —"),
            |l| {
                format!(
                    "{title}   {:.0}%\n{} {}",
                    displayed(l.current(time())),
                    tr("Resets", "Đặt lại"),
                    local(l.reset)
                )
            },
        );
        gtk_label_set_text(p.labels[i], cs(&text).as_ptr());
        gtk_widget_queue_draw(p.gauges[i]);
    }
}
unsafe extern "C" fn copy(_: Obj, _: Obj) {
    let clip = gtk_clipboard_get(gdk_atom_intern_static_string(
        b"CLIPBOARD\0".as_ptr().cast(),
    ));
    let config = serde_json::json!({"statusLine":{"type":"command","command":COMMAND}});
    gtk_clipboard_set_text(clip, cs(&config.to_string()).as_ptr(), -1);
    gtk_clipboard_store(clip);
}
unsafe extern "C" fn changed(w: Obj, _: Obj) {
    let Some(p) = PANEL.get() else { return };
    let Some(index) = p.boxes.iter().position(|&b| b == w) else {
        return;
    };
    let mut options = options();
    let on = gtk_toggle_button_get_active(w) != FALSE;
    if options[index] == on {
        return;
    }
    if crate::opening::save_choice([BAR, REMAINING, NOTICE][index], if on { ON } else { OFF }) {
        options[index] = on;
        SETTINGS.set(options);
        refresh();
        crate::media::wings::refresh_usage();
    } else {
        gtk_toggle_button_set_active(w, options[index] as Int);
    }
}
unsafe extern "C" fn close(w: Obj, _: Int, _: Obj) {
    gtk_widget_destroy(w);
}
unsafe extern "C" fn destroyed(_: Obj, _: Obj) {
    PANEL.set(None);
    stats::select(stats::Mode::Limits, false);
}
unsafe extern "C" fn claude_source(w: Obj, _: Obj) {
    if gtk_toggle_button_get_active(w) == FALSE {
        return;
    }
    stats::select(stats::mode(), false);
}
unsafe extern "C" fn codex_source(w: Obj, _: Obj) {
    if gtk_toggle_button_get_active(w) == FALSE {
        return;
    }
    stats::select(stats::mode(), true);
}
const MODES: [(stats::Mode, &str, &str); 3] = [
    (stats::Mode::Limits, "Limits", "Hạn mức"),
    (stats::Mode::Tokens, "Tokens", "Token"),
    (stats::Mode::Cost, "Cost", "Chi phí"),
];
unsafe extern "C" fn mode_changed(w: Obj, _: Obj) {
    if gtk_toggle_button_get_active(w) == FALSE {
        return;
    }
    let Some(panel) = PANEL.get() else { return };
    if let Some(i) = panel.modes.iter().position(|&b| b == w) {
        stats::select(MODES[i].0, stats::codex_source());
        gtk_window_resize(panel.window, 1, 1);
    }
}
unsafe extern "C" fn reload(_: Obj, _: Obj) {
    stats::load();
}
pub(crate) unsafe extern "C" fn show(_: Obj, _: Obj) {
    if let Some(p) = PANEL.get() {
        gtk_window_present(p.window);
        return;
    }
    let window = gtk_dialog_new();
    gtk_window_set_title(window, cs(crate::language::text(TITLE)).as_ptr());
    let root = gtk_dialog_get_content_area(window);
    gtk_container_set_border_width(root, PAD);
    gtk_box_set_spacing(root, SPACING);
    if codex::installed() {
        let sources = gtk_box_new(HORIZONTAL, SPACING);
        let claude = gtk_radio_button_new_with_label_from_widget(null_mut(), cs("Claude").as_ptr());
        let codex = gtk_radio_button_new_with_label_from_widget(claude, cs("Codex").as_ptr());
        for source in [claude, codex] {
            gtk_toggle_button_set_mode(source, FALSE);
        }
        crate::pack(sources, claude, true);
        crate::pack(sources, codex, true);
        crate::pack(root, sources, false);
        signal!(claude, "toggled", claude_source);
        signal!(codex, "toggled", codex_source);
    }
    let tabs = gtk_box_new(HORIZONTAL, SPACING);
    let mut first = null_mut();
    let modes = MODES.map(|(_, en, vi)| {
        let w = gtk_radio_button_new_with_label_from_widget(first, cs(tr(en, vi)).as_ptr());
        if first.is_null() {
            first = w;
        }
        gtk_toggle_button_set_mode(w, FALSE);
        signal!(w, "toggled", mode_changed);
        crate::pack(tabs, w, true);
        w
    });
    crate::pack(root, tabs, false);
    let quota = gtk_box_new(VERTICAL, SPACING);
    crate::pack(root, quota, false);
    let stats = gtk_box_new(VERTICAL, SPACING);
    let totals = gtk_label_new(null());
    let note = gtk_label_new(null());
    for label in [totals, note] {
        gtk_label_set_xalign(label, 0.);
        crate::pack(stats, label, false);
    }
    let refresh_button = gtk_button_new_with_label(cs(tr("Refresh", "Làm mới")).as_ptr());
    signal!(refresh_button, "clicked", reload);
    crate::pack(stats, refresh_button, false);
    crate::pack(root, stats, false);
    let hint = gtk_label_new(null());
    crate::pack(quota, hint, false);
    let mut gauges = [null_mut(); 2];
    let labels = std::array::from_fn(|i| {
        let row = gtk_box_new(HORIZONTAL, SPACING);
        let label = gtk_label_new(null());
        gtk_label_set_xalign(label, 0.);
        gauges[i] = gauge();
        crate::pack(row, gauges[i], false);
        crate::pack(row, label, true);
        crate::pack(quota, row, false);
        label
    });
    let details = gtk_label_new(null());
    crate::pack(quota, details, false);
    let boxes = std::array::from_fn(|i| {
        let (en, vi) = OPTIONS[i];
        let w = gtk_check_button_new_with_label(cs(tr(en, vi)).as_ptr());
        gtk_toggle_button_set_active(w, options()[i] as Int);
        signal!(w, "toggled", changed);
        crate::pack(quota, w, false);
        w
    });
    let button = gtk_button_new_with_label(
        cs(tr("Copy statusLine entry", "Chép cấu hình statusLine")).as_ptr(),
    );
    signal!(button, "clicked", copy);
    crate::pack(quota, button, false);
    gtk_dialog_add_button(window, cs(tr("Close", "Đóng")).as_ptr(), CLOSE);
    signal!(window, "response", close);
    signal!(window, "destroy", destroyed);
    PANEL.set(Some(Panel {
        window,
        details,
        copy: button,
        quota,
        stats,
        totals,
        note,
        modes,
        hint,
        labels,
        gauges,
        boxes,
    }));
    gtk_widget_show_all(window);
    refresh();
    gtk_window_present(window);
}
