use crate::{gtk::*, language, primary_monitor, ui, x11_monitor};
use std::cell::Cell;
use std::ptr::null_mut;

const TITLE: &str = "Notch Edge Light";
const POPUP: Int = 1;
const SOURCE: Int = 1;
const WARM: (f64, f64, f64) = (1., 0.95, 0.86);
const GLOW: f64 = 0.6;
#[derive(Copy, Clone, Default, Eq, PartialEq)]
enum Level {
    #[default]
    Off,
    Soft,
    Medium,
    Strong,
}
impl Level {
    fn next(self) -> Self {
        match self {
            Self::Off => Self::Soft,
            Self::Soft => Self::Medium,
            Self::Medium => Self::Strong,
            Self::Strong => Self::Off,
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Off => "Edge light",
            Self::Soft => "Light: Soft",
            Self::Medium => "Light: Medium",
            Self::Strong => "Light: Strong",
        }
    }
    fn width(self) -> Int {
        match self {
            Self::Off => 0,
            Self::Soft => 40,
            Self::Medium => 80,
            Self::Strong => 130,
        }
    }
}
thread_local! {
 static BUTTON:Cell<Obj>=const{Cell::new(null_mut())};
 static LEVEL:Cell<Level>=const{Cell::new(Level::Off)};
 static WINDOW:Cell<Obj>=const{Cell::new(null_mut())};
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_window_new(kind: Int) -> Obj;
    fn gtk_window_get_application(window: Obj) -> Obj;
    fn gtk_window_set_accept_focus(window: Obj, on: Int);
    fn gtk_window_set_focus_on_map(window: Obj, on: Int);
    fn gtk_widget_set_app_paintable(w: Obj, on: Int);
    fn gtk_widget_realize(w: Obj);
    fn gtk_widget_get_window(w: Obj) -> Obj;
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_widget_is_composited(w: Obj) -> Int;
    fn gtk_widget_shape_combine_region(w: Obj, r: Obj);
    fn gtk_widget_input_shape_combine_region(w: Obj, r: Obj);
    fn gtk_bin_get_child(widget: Obj) -> Obj;
    fn gtk_button_set_label(w: Obj, s: Str);
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_window_set_pass_through(w: Obj, on: Int);
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_region_create() -> Obj;
    fn cairo_region_create_rectangle(r: *const Rectangle) -> Obj;
    fn cairo_region_subtract_rectangle(region: Obj, r: *const Rectangle) -> Int;
    fn cairo_region_destroy(region: Obj);
    fn cairo_region_num_rectangles(region: Obj) -> Int;
    fn cairo_region_get_rectangle(region: Obj, i: Int, r: *mut Rectangle);
    fn cairo_clip(cr: Obj);
    fn cairo_set_operator(cr: Obj, op: Int);
    fn cairo_set_source_rgba(cr: Obj, r: f64, g: f64, b: f64, a: f64);
    fn cairo_rectangle(cr: Obj, x: f64, y: f64, w: f64, h: f64);
    fn cairo_fill(cr: Obj);
    fn cairo_paint(cr: Obj);
}
pub(super) unsafe fn button() -> Obj {
    let button = gtk_button_new();
    BUTTON.set(button);
    gtk_button_set_label(button, cs(Level::Off.title()).as_ptr());
    language::label(gtk_bin_get_child(button), Level::Off.title());
    language::tooltip(button, "Cycle the screen edge light");
    signal!(button, "clicked", cycle);
    button
}
unsafe extern "C" fn cycle(button: Obj, _: Obj) {
    set_level(button, LEVEL.get().next());
}
pub(crate) fn guide_action() -> Option<&'static str> {
    match LEVEL.get() {
        Level::Off => Some("Edge light"),
        Level::Soft | Level::Medium => Some("Brighter"),
        Level::Strong => None,
    }
}
pub(crate) unsafe fn brighten() {
    let button = BUTTON.get();
    if !button.is_null() {
        set_level(
            button,
            if LEVEL.get() == Level::Off {
                Level::Medium
            } else {
                Level::Strong
            },
        );
    }
}
unsafe fn set_level(button: Obj, next: Level) {
    let Some(u) = ui() else { return };
    LEVEL.set(next);
    crate::mirror::update_guide();
    language::label(gtk_bin_get_child(button), next.title());
    language::tooltip(button, next.title());
    if next == Level::Off {
        let window = WINDOW.replace(null_mut());
        if !window.is_null() {
            gtk_widget_destroy(window);
        }
        return;
    }
    let mut window = WINDOW.get();
    if window.is_null() {
        window = if x11_monitor(u.window).is_some() {
            gtk_window_new(POPUP)
        } else {
            gtk_application_window_new(gtk_window_get_application(u.window))
        };
        gtk_window_set_title(window, cs(TITLE).as_ptr());
        gtk_window_set_decorated(window, FALSE);
        gtk_window_set_accept_focus(window, FALSE);
        gtk_window_set_focus_on_map(window, FALSE);
        gtk_window_set_skip_taskbar_hint(window, TRUE);
        gtk_window_set_skip_pager_hint(window, TRUE);
        gtk_window_set_keep_above(window, TRUE);
        gtk_window_stick(window);
        let vis = gdk_screen_get_rgba_visual(gtk_widget_get_screen(window));
        if !vis.is_null() {
            gtk_widget_set_visual(window, vis);
        }
        gtk_widget_set_app_paintable(window, TRUE);
        signal!(window, "draw", draw);
        gtk_widget_realize(window);
        let shape = cairo_region_create();
        gtk_widget_input_shape_combine_region(window, shape);
        cairo_region_destroy(shape);
        gdk_window_set_pass_through(gtk_widget_get_window(window), TRUE);
        WINDOW.set(window);
    }
    update();
    gtk_widget_show(window);
}
unsafe fn geometry() -> Option<(Rectangle, Rectangle)> {
    let u = ui()?;
    let mon = primary_monitor(u.window)?;
    let mut screen = Rectangle::default();
    gdk_monitor_get_geometry(mon, &mut screen);
    let mut x = 0;
    let mut y = 0;
    let width = gtk_widget_get_allocated_width(u.window);
    let height = gtk_widget_get_allocated_height(u.window);
    if x11_monitor(u.window).is_some() {
        gtk_window_get_position(u.window, &mut x, &mut y);
    } else {
        let mut work = Rectangle::default();
        gdk_monitor_get_workarea(mon, &mut work);
        x = work.x + (work.width - width) / 2;
        y = work.y;
    }
    Some((
        screen,
        Rectangle {
            x: x - screen.x,
            y: y - screen.y,
            width,
            height,
        },
    ))
}
unsafe fn region(screen: Rectangle, cut: Rectangle, width: Int) -> Obj {
    let area = Rectangle {
        x: 0,
        y: 0,
        width: screen.width,
        height: screen.height,
    };
    let r = cairo_region_create_rectangle(&area);
    let inner = Rectangle {
        x: width,
        y: width,
        width: (screen.width - width * 2).max(0),
        height: (screen.height - width * 2).max(0),
    };
    cairo_region_subtract_rectangle(r, &inner);
    cairo_region_subtract_rectangle(r, &cut);
    r
}
pub(super) unsafe fn update() {
    let window = WINDOW.get();
    if window.is_null() {
        return;
    }
    let Some((screen, cut)) = geometry() else {
        return;
    };
    gtk_window_move(window, screen.x, screen.y);
    gtk_window_resize(window, screen.width, screen.height);
    if gtk_widget_is_composited(window) == FALSE {
        let r = region(screen, cut, LEVEL.get().width());
        gtk_widget_shape_combine_region(window, r);
        cairo_region_destroy(r);
    }
    gtk_widget_queue_draw(window);
}
unsafe extern "C" fn draw(window: Obj, cr: Obj, _: Obj) -> Int {
    let Some((screen, cut)) = geometry() else {
        return FALSE;
    };
    let w = LEVEL.get().width();
    let composited = gtk_widget_is_composited(window) != FALSE;
    let blur = if composited {
        (f64::from(w) * GLOW).round() as Int
    } else {
        0
    };
    cairo_set_operator(cr, SOURCE);
    cairo_set_source_rgba(cr, 0., 0., 0., 0.);
    cairo_paint(cr);
    let shape = region(screen, cut, w + blur);
    for idx in 0..cairo_region_num_rectangles(shape) {
        let mut r = Rectangle::default();
        cairo_region_get_rectangle(shape, idx, &mut r);
        cairo_rectangle(
            cr,
            f64::from(r.x),
            f64::from(r.y),
            f64::from(r.width),
            f64::from(r.height),
        );
    }
    cairo_clip(cr);
    cairo_region_destroy(shape);
    for inset in 0..=blur {
        let t = if blur == 0 {
            0.
        } else {
            f64::from(inset) / f64::from(blur)
        };
        let alpha = if inset == 0 {
            1.
        } else {
            (1. - t).powi(2) * 0.55
        };
        let d = f64::from(w + inset);
        let sw = f64::from(screen.width);
        let sh = f64::from(screen.height);
        let thickness = if inset == 0 { d } else { 1. };
        let pos = d - thickness;
        cairo_set_source_rgba(cr, WARM.0, WARM.1, WARM.2, alpha);
        cairo_rectangle(cr, pos, pos, sw - pos * 2., thickness);
        cairo_rectangle(cr, pos, sh - d, sw - pos * 2., thickness);
        cairo_rectangle(cr, pos, d, thickness, (sh - d * 2.).max(0.));
        cairo_rectangle(cr, sw - d, d, thickness, (sh - d * 2.).max(0.));
        cairo_fill(cr);
    }
    TRUE
}
