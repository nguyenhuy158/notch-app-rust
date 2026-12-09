use super::*;
use crate::gtk::signal;
use std::cell::OnceCell;

pub(crate) const SETTING: &str = "notch/album-glow";
pub(crate) const OFF: &str = "off";
pub(crate) const ON: &str = "on";
const DEPTH: Int = 9;
const OPACITY: f64 = 0.7;
const POPUP: Int = 1;
const CLEAR: Int = 0;
const OVER: Int = 2;
const COBALT: (f64, f64, f64) = (0.15, 0.29, 0.64);
const GOLD: (f64, f64, f64) = (0.95, 0.76, 0.31);
const MIDPOINT: f64 = 0.5;
const FADE_MS: u128 = 400;
const SETTLE_MS: u128 = 350;

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_window_new(kind: Int) -> Obj;
    fn gtk_widget_set_app_paintable(w: Obj, value: Int);
    fn gtk_widget_realize(w: Obj);
    fn gtk_widget_get_window(w: Obj) -> Obj;
    fn gtk_widget_is_composited(w: Obj) -> Int;
    fn gtk_widget_input_shape_combine_region(widget: Obj, region: Obj);
    fn gtk_widget_set_opacity(w: Obj, alpha: f64);
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_window_set_pass_through(w: Obj, on: Int);
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_power_profile_monitor_dup_default() -> Obj;
    fn g_power_profile_monitor_get_power_saver_enabled(m: Obj) -> Int;
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_region_create() -> Obj;
    fn cairo_region_destroy(region: Obj);
    fn cairo_set_operator(cr: Obj, op: Int);
    fn cairo_paint(cr: Obj);
    fn cairo_set_source_rgba(cr: Obj, r: f64, g: f64, b: f64, a: f64);
    fn cairo_set_source(cr: Obj, pattern: Obj);
    fn cairo_pattern_create_linear(x: f64, y: f64, ex: f64, ey: f64) -> Obj;
    fn cairo_pattern_add_color_stop_rgba(
        pattern: Obj,
        position: f64,
        r: f64,
        g: f64,
        b: f64,
        a: f64,
    );
    fn cairo_pattern_destroy(pattern: Obj);
    fn cairo_fill(cr: Obj);
    fn cairo_clip(cr: Obj);
    fn cairo_save(cr: Obj);
    fn cairo_restore(cr: Obj);
}
type Tint = (f64, f64, f64);
#[derive(Clone, Copy, PartialEq)]
struct Frame {
    x: Int,
    y: Int,
    width: Int,
    height: Int,
    tint: Tint,
    painted: bool,
    composited: bool,
}
struct Glow {
    popup: Cell<Obj>,
    monitor: Obj,
    frame: Cell<Option<Frame>>,
    start: Cell<Instant>,
    fade: Cell<UInt>,
}
thread_local! {
 static GLOW:OnceCell<Glow>=const{OnceCell::new()};
 static ENABLED:Cell<bool>=Cell::new(crate::shelf::state_file(SETTING).ok().and_then(|p|std::fs::read_to_string(p).ok()).as_deref()!=Some(OFF));
}
pub(crate) fn enabled() -> bool {
    ENABLED.get()
}
pub(crate) unsafe fn set_enabled(on: bool) {
    ENABLED.set(on);
    refresh();
}
pub(crate) unsafe fn initialize(w: Obj) {
    let monitor = g_power_profile_monitor_dup_default();
    if !monitor.is_null() {
        signal!(monitor, "notify::power-saver-enabled", power);
    }
    signal!(w, "composited-changed", compositor);
    GLOW.with(|g| {
        let _ = g.set(Glow {
            popup: Cell::new(null_mut()),
            monitor,
            frame: Cell::new(None),
            start: Cell::new(Instant::now()),
            fade: Cell::new(0),
        });
    });
}
unsafe extern "C" fn power(_: Obj, _: Obj, _: Obj) {
    refresh();
}
unsafe extern "C" fn compositor(_: Obj, _: Obj) {
    refresh();
}
unsafe fn desired(g: &Glow) -> Option<Frame> {
    let u = crate::ui()?;
    let w = wings()?;
    if !enabled()
        || !w.collapsed.get()
        || !w.playing.get()
        || !w.has_art.get()
        || w.alert.get()
        || u.expanded.get()
        || u.animation.get() != 0
        || u.cleaner.showing()
        || (!g.monitor.is_null()
            && g_power_profile_monitor_get_power_saver_enabled(g.monitor) != FALSE)
    {
        return None;
    }
    let m = crate::x11_monitor(u.window)?;
    let mut screen = Rectangle::default();
    gdk_monitor_get_geometry(m, &mut screen);
    let (width, height) = crate::closed_size(u.window);
    let (x, y) = crate::centered(screen, width);
    Some(Frame {
        x,
        y,
        width,
        height,
        tint: super::accent::effective(w.accent.get()),
        painted: crate::media::current_skin() == crate::media::skin::Skin::VanGogh,
        composited: gtk_widget_is_composited(u.window) != FALSE,
    })
}
unsafe fn popup(g: &Glow) -> Obj {
    if !g.popup.get().is_null() {
        return g.popup.get();
    }
    let win = gtk_window_new(POPUP);
    gtk_window_set_title(win, cs("Notch artwork glow").as_ptr());
    let visual = gdk_screen_get_rgba_visual(gtk_widget_get_screen(win));
    if !visual.is_null() {
        gtk_widget_set_visual(win, visual);
    }
    gtk_widget_set_app_paintable(win, TRUE);
    signal!(win, "draw", draw);
    gtk_widget_realize(win);
    gdk_window_set_pass_through(gtk_widget_get_window(win), TRUE);
    let empty = cairo_region_create();
    gtk_widget_input_shape_combine_region(win, empty);
    cairo_region_destroy(empty);
    g.popup.set(win);
    win
}
pub(crate) unsafe fn refresh() {
    GLOW.with(|cell| {
        let Some(g) = cell.get() else {
            return;
        };
        let next = desired(g);
        let old = g.frame.replace(next);
        if old == next {
            return;
        }
        let win = g.popup.get();
        if next.is_none() || next.is_some_and(|f| !f.composited) {
            if !win.is_null() {
                gtk_widget_hide(win);
            }
            crate::cancel(&g.fade);
        } else if let Some(f) = next {
            let win = popup(g);
            gtk_window_move(win, f.x, f.y);
            gtk_window_resize(win, f.width, f.height + DEPTH);
            if !old.is_some_and(|v| v.composited) {
                g.start.set(Instant::now());
                gtk_widget_set_opacity(win, 0.);
                g.fade.set(g_timeout_add(FRAME_MS, fade, null_mut()));
            }
            gtk_widget_show(win);
            gtk_widget_queue_draw(win);
        }
        if let Some(u) = crate::ui() {
            gtk_widget_queue_draw(u.root);
        }
    });
}
fn opacity(elapsed_ms: u128) -> f64 {
    let fraction = (elapsed_ms.saturating_sub(SETTLE_MS) as f64 / FADE_MS as f64).min(1.);
    fraction * fraction
}
unsafe extern "C" fn fade(_: Obj) -> Int {
    GLOW.with(|cell| {
        let Some(g) = cell.get() else {
            return FALSE;
        };
        let ratio = opacity(g.start.get().elapsed().as_millis());
        gtk_widget_set_opacity(g.popup.get(), ratio);
        if ratio < 1. {
            TRUE
        } else {
            g.fade.set(0);
            FALSE
        }
    })
}
unsafe fn strokes(cr: Obj, f: Frame) {
    for depth in (1..=DEPTH).rev() {
        let alpha = OPACITY / f64::from(DEPTH);
        if f.painted {
            let p = cairo_pattern_create_linear(0., 0., f.width.into(), 0.);
            for (pos, (r, g, b)) in [(0., COBALT), (MIDPOINT, GOLD), (1., COBALT)] {
                cairo_pattern_add_color_stop_rgba(p, pos, r, g, b, alpha);
            }
            cairo_set_source(cr, p);
            cairo_pattern_destroy(p);
        } else {
            let (r, g, b) = f.tint;
            cairo_set_source_rgba(cr, r, g, b, alpha);
        }
        crate::shape::outline(cr, f.width, f.height);
        cairo_set_line_width(cr, f64::from(depth) * 2.);
        cairo_stroke(cr);
    }
}
unsafe extern "C" fn draw(_: Obj, cr: Obj, _: Obj) -> Int {
    cairo_set_operator(cr, CLEAR);
    cairo_paint(cr);
    GLOW.with(|c| {
        if let Some(f) = c.get().and_then(|g| g.frame.get()) {
            cairo_set_operator(cr, OVER);
            strokes(cr, f);
            cairo_set_operator(cr, CLEAR);
            crate::shape::outline(cr, f.width, f.height);
            cairo_fill(cr);
        }
    });
    TRUE
}
pub(crate) unsafe fn fallback(cr: Obj) {
    GLOW.with(|c| {
        if let Some(f) = c
            .get()
            .and_then(|g| g.frame.get())
            .filter(|f| !f.composited)
        {
            cairo_save(cr);
            crate::shape::outline(cr, f.width, f.height);
            cairo_clip(cr);
            strokes(cr, f);
            cairo_restore(cr);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glow_waits_for_collapse_and_stops_fading() {
        assert_eq!(opacity(SETTLE_MS), 0.);
        assert_eq!(opacity(SETTLE_MS + FADE_MS / 2), 0.25);
        assert_eq!(opacity(SETTLE_MS + FADE_MS + 1), 1.);
    }
}
