mod awake;
mod biometrics;
mod cleaner;
mod chirp;
mod usage;
mod projects;
mod calendar;
mod focus;
mod edge_light;
mod gtk;
mod language;
mod media;
mod mirror;
mod opening;
mod network;
mod pet;
mod push;
mod premium;
mod vietqr;
mod welcome;
mod live;
mod mascot;
mod screenshots;
mod shape;
mod fullscreen;
mod displays;
mod shelf;
mod shelf_ui;
mod sound;
mod system;
use gtk::*;
use std::cell::Cell;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

const TOGGLE_ARGUMENT: &str = "--toggle";
const APP_ID: &str = "io.github.nguyenhuy158.Notch";
const CLOSED: (i32, i32) = (184, 32);
const OPEN: (i32, i32) = (460, 164);
const HEADER_GAP: Int = 6;
const HEADER_TAB_ICON: Int = 12;
const ALIGN_CENTER: Int = 3;
const COMBINED_WIDTH: i32 = 620;
const COMBINED_HEIGHT: i32 = 184;
const STACKED_HEIGHT: i32 = 300;
const COMPACT_SPACING: i32 = 2;
const PLAYER_WIDTH: i32 = 350;
const STACKED_PLAYER_HEIGHT: i32 = 98;
const NATURAL_SIZE: i32 = -1;
const COLLAPSE_DELAY: u32 = 500;
const ANIMATION_TICK: u32 = 16;
const ANIMATION_TIME: Duration = Duration::from_millis(175);
const ESCAPE: u32 = 0xff1b;

#[derive(Clone, Copy)]
struct Motion {
    start: Instant,
    from: (i32, i32),
    to: (i32, i32),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Chirp,
    Ai,
    Projects,
    Live,
    Media,
    Files,
    System,
    Sound,
    Calendar,
    Mirror,
}
struct Ui {
    chirp: chirp::Panel,
    ai: usage::tab::View,
    projects: projects::Panel,
    push: push::Panel,
    live: live::Panel,
    cleaner: cleaner::Cleaner,
    welcome: welcome::Card,
    opening: opening::Opening,
    tab: Cell<Tab>,
    system: &'static system::Panel,
    music_button: Obj,
    system_button: Obj,
    sound_button: Obj,
    calendar: calendar::Panel,
    calendar_button: Obj,
    content: Obj,
    player: Obj,
    divider: Obj,
    mirror_button: Obj,
    files: shelf_ui::Panel,
    app: Obj,
    window: Obj,
    root: Obj,
    header: Obj,
    closed: Obj,
    expanded: Cell<bool>,
    width: Cell<i32>,
    placement_action: Obj,
    panel_height: Cell<i32>,
    display_anchor: Cell<Option<(i32, i32)>>,
    display_timer: Cell<u32>,
    motion: Cell<Motion>,
    animation: Cell<u32>,
    leave: Cell<u32>,
}
thread_local! {static UI:Cell<*const Ui>=const{Cell::new(null())};}
fn ui() -> Option<&'static Ui> {
    unsafe { UI.get().as_ref() }
}
unsafe fn pack(b: Obj, c: Obj, expand: bool) {
    gtk_box_pack_start(b, c, expand as i32, expand as i32, 0);
}
unsafe fn name(w: Obj, n: &str) {
    gtk_widget_set_name(w, cs(n).as_ptr());
}
unsafe fn info(w: Obj, n: &str) {
    let s = cs(n);
    gtk_widget_set_tooltip_text(w, s.as_ptr());
    atk_object_set_name(gtk_widget_get_accessible(w), s.as_ptr());
}
unsafe fn icon(s: &str, size: i32) -> Obj {
    let i = gtk_image_new_from_icon_name(cs(s).as_ptr(), GTK_ICON_BUTTON);
    gtk_image_set_pixel_size(i, size);
    i
}
unsafe fn button(icon_name: &str, title: &str) -> Obj {
    let b = gtk_button_new();
    gtk_button_set_image(b, icon(icon_name, 16));
    info(b, title);
    b
}
fn centered(work: Rectangle, width: i32) -> (i32, i32) {
    (work.x + (work.width - width) / 2, work.y)
}
unsafe fn primary_monitor(window: Obj) -> Option<Obj> {
    let d = gtk_widget_get_display(window);
    let mut m = gdk_display_get_primary_monitor(d);
    if m.is_null() {
        m = gdk_display_get_monitor(d, 0)
    }
    (!m.is_null()).then_some(m)
}
unsafe fn x11_monitor(window: Obj) -> Option<Obj> {
    let d = gtk_widget_get_display(window);
    let t = g_type_from_name(cs("GdkX11Display").as_ptr());
    if t == 0 || g_type_check_instance_is_a(d, t) == FALSE {
        return None;
    }
    if let Some((x, y)) = ui().and_then(|u| u.display_anchor.get()) {
        let monitor = gdk_display_get_monitor_at_point(d, x, y);
        if !monitor.is_null() {
            return Some(monitor);
        }
    }
    primary_monitor(window)
}

unsafe fn pointer_monitor_center(window: Obj) -> Option<(i32, i32)> {
    let display = gtk_widget_get_display(window);
    let seat = gdk_display_get_default_seat(display);
    if seat.is_null() {
        return None;
    }
    let pointer = gdk_seat_get_pointer(seat);
    if pointer.is_null() {
        return None;
    }
    let (mut x, mut y) = (0, 0);
    gdk_device_get_position(pointer, null_mut(), &mut x, &mut y);
    let monitor = gdk_display_get_monitor_at_point(display, x, y);
    if monitor.is_null() {
        return None;
    }
    let mut rect = Rectangle::default();
    gdk_monitor_get_geometry(monitor, &mut rect);
    Some((rect.x + rect.width / 2, rect.y + rect.height / 2))
}

unsafe extern "C" fn follow_pointer(_: Obj) -> Int {
    let Some(u) = ui() else { return FALSE };
    if !u.expanded.get() {
        let anchor = pointer_monitor_center(u.window);
        if u.display_anchor.replace(anchor) != anchor {
            displays::follow(u);
            fullscreen::refresh();
            size(u, closed_size(u.window));
        }
    }
    TRUE
}

const PLACEMENT_ACTION: &str = "display-placement";
const PRIMARY_DISPLAY: &str = "primary";
const POINTER_DISPLAY: &str = "pointer";
const PINNED_DISPLAY: &str = "pinned";

unsafe fn publish_placement(u: &Ui) {
    if displays::all(u) {
        let mode = displays::placement(u);
        g_simple_action_set_state(u.placement_action, g_variant_new_string(cs(&mode).as_ptr()));
        return;
    }
    let mode = if u.opening.display.get() == opening::Display::Primary {
        PRIMARY_DISPLAY
    } else if u.expanded.get() {
        PINNED_DISPLAY
    } else {
        POINTER_DISPLAY
    };
    g_simple_action_set_state(u.placement_action, g_variant_new_string(cs(mode).as_ptr()));
}

const PANEL_HEIGHT_ACTION: &str = "gnome-panel-height";
const INT32_TYPE: &[u8] = b"i\0";
const MAX_PANEL_HEIGHT: i32 = 256;

unsafe extern "C" fn panel_height_changed(_: Obj, value: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    let height = g_variant_get_int32(value).clamp(0, MAX_PANEL_HEIGHT);
    if u.panel_height.replace(height) != height {
        gtk_widget_set_margin_top(u.header, height);
        if u.expanded.get() && u.animation.get() == 0 {
            size(u, u.motion.get().to);
        }
    }
}

unsafe fn apply_display_mode(u: &Ui) {
    const FOLLOW_INTERVAL_MS: UInt = 250;
    publish_placement(u);
    cancel(&u.display_timer);
    displays::configure(u);
    if u.opening.display.get() != opening::Display::Primary && x11_monitor(u.window).is_some() {
        follow_pointer(null_mut());
        u.display_timer.set(g_timeout_add(FOLLOW_INTERVAL_MS, follow_pointer, null_mut()));
    } else {
        u.display_anchor.set(None);
        fullscreen::refresh();
        if u.expanded.get() {
            set_open(u, true);
        }
        adjust_x(u);
    }
}
fn collapsed_height(screen: Rectangle, work: Rectangle) -> i32 {
    let panel = work.y - screen.y;
    if panel > 0 {
        panel.min(CLOSED.1)
    } else {
        CLOSED.1
    }
}
unsafe fn closed_size(window: Obj) -> (i32, i32) {
    if ui().is_some_and(|u| u.welcome.showing()) {
        return welcome::SIZE;
    }
    if let Some(dimensions) = ui().and_then(|u| u.push.size().filter(|_| !u.cleaner.showing())) {return dimensions;}
    let Some(m) = x11_monitor(window) else {
        return (media::wings::collapsed_width(CLOSED.1), CLOSED.1);
    };
    let mut screen = Rectangle::default();
    let mut work = Rectangle::default();
    gdk_monitor_get_geometry(m, &mut screen);
    gdk_monitor_get_workarea(m, &mut work);
    let height = collapsed_height(screen, work);
    (media::wings::collapsed_width(height), height)
}
unsafe fn adjust_x(u: &Ui) {
    let Some(m) = x11_monitor(u.window) else {
        u.opening.layout.use_toolbar();
        return;
    };
    let mut screen = Rectangle::default();
    gdk_monitor_get_geometry(m, &mut screen);
    u.opening.layout.position(u, screen);
    let clipped = (u.width.get() - screen.width).max(0) / 2;
    gtk_widget_set_margin_start(u.header, clipped);
    gtk_widget_set_margin_end(u.header, clipped);
    let (x, y) = centered(screen, u.width.get());
    let (mut px, mut py) = (0, 0);
    gtk_window_get_position(u.window, &mut px, &mut py);
    media::wings::glow::refresh();
    if px != x || py != y {
        gtk_window_move(u.window, x, y);
    }
}
unsafe extern "C" fn screen_changed(_: Obj, _: Obj) {
    if let Some(u) = ui() { displays::rebuild(u); }
    fullscreen::refresh();
    edge_light::update();
    if let Some(u) = ui() {
        if u.expanded.get() {
            set_open(u, true);
            adjust_x(u);
        } else {
            size(u, closed_size(u.window));
        }
    }
}
unsafe extern "C" fn configured(_: Obj, _: Obj, _: Obj) -> Int {
    edge_light::update();
    if let Some(u) = ui() {
        adjust_x(u);
    }
    FALSE
}
unsafe fn cancel(source: &Cell<u32>) {
    let n = source.replace(0);
    if n != 0 {
        g_source_remove(n);
    }
}
fn tween(m: Motion, elapsed: Duration) -> (i32, i32) {
    let remaining = 1. - (elapsed.as_secs_f64() / ANIMATION_TIME.as_secs_f64()).min(1.);
    let progress = 1. - remaining.powi(3);
    let size = |a: i32, b: i32| (a as f64 + (b - a) as f64 * progress).round() as i32;
    (size(m.from.0, m.to.0), size(m.from.1, m.to.1))
}
unsafe fn size(u: &Ui, (width, height): (i32, i32)) {
    let height = height + if u.expanded.get() { u.panel_height.get() } else { 0 };
    u.width.set(width);
    gtk_widget_set_size_request(u.root, width, height);
    gtk_window_resize(u.window, width, height);
    adjust_x(u);
}
unsafe extern "C" fn step(_: Obj) -> Int {
    let Some(u) = ui() else {
        return FALSE;
    };
    let motion = u.motion.get();
    let elapsed = motion.start.elapsed();
    size(u, tween(motion, elapsed));
    if elapsed >= ANIMATION_TIME {
        u.animation.set(0);
        if !u.expanded.get() {u.push.resume();}
        media::wings::glow::refresh();
        gtk_widget_set_visible(u.header, u.expanded.get() as i32);
        u.push.visibility(u);
        return FALSE;
    }
    TRUE
}
unsafe fn select_tab(u: &Ui, tab: Tab) {
    u.tab.set(tab);
    render_open(u, true);
}
unsafe extern "C" fn tab_clicked(button: Obj, _: Obj) {
    if let Some(u) = ui() {
        let tabs = [
            (u.music_button, Tab::Media),
            (u.live.button, Tab::Live),
            (u.chirp.button,Tab::Chirp),
            (u.ai.button,Tab::Ai),
            (u.projects.button,Tab::Projects),
            (u.calendar_button, Tab::Calendar),
            (u.mirror_button, Tab::Mirror),
            (u.sound_button, Tab::Sound),
            (u.system_button, Tab::System),
        ];
        if let Some((_, tab)) = tabs.into_iter().find(|(widget, _)| *widget == button) {
            if tab==Tab::Chirp {u.chirp.review()}
            select_tab(u, tab);
        }
    }
}
unsafe fn tab_button(tabs: Obj, symbol: &str, label: &'static str) -> Obj {
    let button = gtk_button_new();
    gtk_button_set_image(button, icon(symbol, HEADER_TAB_ICON));
    language::tooltip(button, label);
    pack(tabs, button, false);
    signal!(button, "clicked", tab_clicked);
    button
}
unsafe fn resize_closed() {
    if let Some(u) = ui() {
        displays::resize(u);
        if !u.expanded.get() {
            set_open(u, false);
        }
    }
}
fn agenda_size(width: i32) -> (i32, i32) {
    if width >= COMBINED_WIDTH {
        (COMBINED_WIDTH, COMBINED_HEIGHT)
    } else {
        (width.min(OPEN.0), STACKED_HEIGHT)
    }
}
unsafe fn work_width(u: &Ui) -> i32 {
    let native = gtk_widget_get_window(u.window);
    let monitor = x11_monitor(u.window).or_else(|| {
        if !native.is_null() {
            let m = gdk_display_get_monitor_at_window(gtk_widget_get_display(u.window), native);
            if !m.is_null() {
                return Some(m);
            }
        }
        primary_monitor(u.window)
    });
    let Some(m) = monitor else {
        return COMBINED_WIDTH;
    };
    let mut work = Rectangle::default();
    gdk_monitor_get_workarea(m, &mut work);
    if work.width > 0 {
        work.width
    } else {
        COMBINED_WIDTH
    }
}
unsafe fn arrange(u: &Ui, combined: bool, stacked: bool, visible: bool) {
    let horizontal = combined && !stacked;
    gtk_orientable_set_orientation(u.content, if stacked { VERTICAL } else { HORIZONTAL });
    gtk_orientable_set_orientation(u.divider, if stacked { HORIZONTAL } else { VERTICAL });
    gtk_box_set_child_packing(
        u.content,
        u.player,
        (!combined) as i32,
        TRUE,
        0,
        GTK_PACK_START,
    );
    gtk_widget_set_size_request(
        u.player,
        if horizontal {
            (f64::from(PLAYER_WIDTH) * u.opening.expanded_scale()).round() as i32
        } else {
            NATURAL_SIZE
        },
        if stacked {
            STACKED_PLAYER_HEIGHT
        } else {
            NATURAL_SIZE
        },
    );
    gtk_widget_set_visible(u.divider, combined as i32);
    gtk_widget_set_visible(u.content, visible as i32);
    shelf_ui::class(u.content, "combined", combined);
    shelf_ui::class(u.content, "stacked", stacked);
}
unsafe fn set_open(u: &Ui, on: bool) {
    u.welcome.interrupt(u);
    usage::popover::dismiss();
    if on && !u.expanded.get() {
        if let Some(tab) = u.opening.preferred_tab() {
            u.tab.set(tab);
        }
    }
    render_open(u, on);
}
unsafe fn render_open(u: &Ui, on: bool) {
    if u.cleaner.showing() || u.welcome.showing() {
        return;
    }
    u.opening.stop();
    u.opening.layout.theme();
    cancel(&u.leave);
    let tab = u.tab.get();
    let width = work_width(u);
    shelf_ui::class(u.header, "compact", width < OPEN.0);
    gtk_box_set_spacing(
        u.header,
        if width < OPEN.0 {
            COMPACT_SPACING
        } else {
            HEADER_GAP
        },
    );
    let scale = u.opening.expanded_scale();
    let logical_width = (f64::from(width) / scale).floor() as i32;
    let combined = on && tab == Tab::Media;
    arrange(
        u,
        combined,
        combined && logical_width < COMBINED_WIDTH,
        on && matches!(tab, Tab::Media | Tab::Calendar),
    );
    let to = match (on, tab) {
        (false, _) => closed_size(u.window),
        (true, Tab::Media) if combined => agenda_size(logical_width),
        (true, Tab::Media | Tab::Sound) => OPEN,
        (true, Tab::Live) => u.live.size(),
        (true, Tab::Projects) => (width.min(projects::SIZE.0),projects::SIZE.1),
        (true, Tab::Ai) => u.ai.size(logical_width),
        (true, Tab::Chirp) => u.chirp.size(),
        (true, Tab::Mirror) => mirror::size(),
        (true, Tab::Files) => shelf_ui::OPEN_SHELF,
        (true, Tab::Calendar) => (
            logical_width.min(calendar::OPEN_CALENDAR.0),
            calendar::OPEN_CALENDAR.1,
        ),
        (true, Tab::System) => system::OPEN_SYSTEM,
    };
    let to = if on {
        let scaled = |points| (f64::from(points) * scale).round() as i32;
        (scaled(to.0).min(width), scaled(to.1))
    } else { to };
    u.projects.display(on && tab==Tab::Projects);
    u.ai.display(on && tab==Tab::Ai);
    u.chirp.display(on && tab==Tab::Chirp);
    shelf_ui::class(u.chirp.button,"selected",tab==Tab::Chirp);
    u.live.display(on && tab == Tab::Live);
    shelf_ui::class(u.live.button, "selected", tab == Tab::Live);
    shelf_ui::class(u.music_button, "selected", tab == Tab::Media);
    u.files.display(on && tab == Tab::Files);
    mirror::visible(on && tab == Tab::Mirror);
    shelf_ui::class(u.mirror_button, "selected", tab == Tab::Mirror);
    sound::visible(on && tab == Tab::Sound);
    shelf_ui::class(u.sound_button, "selected", tab == Tab::Sound);
    u.calendar.display(combined || on && tab == Tab::Calendar);
    u.calendar.watch_mirror(on && tab==Tab::Mirror);
    shelf_ui::class(u.calendar_button, "selected", tab == Tab::Calendar);
    u.system.display(on && tab == Tab::System);
    shelf_ui::class(u.system_button, "selected", tab == Tab::System);
    media::visible(on && tab == Tab::Media, !on || displays::multiple());
    let was_open = u.expanded.replace(on);
    fullscreen::refresh();
    if was_open != on {
        publish_placement(u);
    }
    if was_open == on && u.motion.get().to == to {
        return;
    }
    cancel(&u.animation);
    let from = (
        gtk_widget_get_allocated_width(u.window),
        gtk_widget_get_allocated_height(u.window),
    );
    gtk_widget_set_visible(u.header, on as i32);
    u.push.visibility(u);
    u.motion.set(Motion {
        start: Instant::now(),
        from,
        to,
    });
    u.animation
        .set(g_timeout_add(ANIMATION_TICK, step, null_mut()));
}
unsafe extern "C" fn left(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        u.opening.stop();
        if !media::choosing_style()
            && !focus::menu_open()
            && !u.files.dialog.get()
            && u.expanded.get()
            && u.leave.get() == 0
        {
            u.leave
                .set(g_timeout_add(COLLAPSE_DELAY, maybe_close, null_mut()));
        }
    }
}
unsafe extern "C" fn maybe_close(_: Obj) -> Int {
    if let Some(u) = ui() {
        if awake::menu_open() || media::dragging_tape() || u.opening.menu_open() || sound::menu_open() {
            return TRUE;
        }
        u.leave.set(0);
        let outside = if x11_monitor(u.window).is_some() {
            !mirror::pointer_in_window(u.window)
        } else {
            let seat = gdk_display_get_default_seat(gtk_widget_get_display(u.window));
            let pointer = if seat.is_null() { null_mut() } else { gdk_seat_get_pointer(seat) };
            let under = if pointer.is_null() { null_mut() } else {
                gdk_device_get_window_at_position(pointer, null_mut(), null_mut())
            };
            under.is_null() || gdk_window_get_toplevel(under) != gtk_widget_get_window(u.window)
        };
        if outside && !u.opening.layout.hovered() && !focus::menu_open() {
            set_open(u, false);
        }
    }
    FALSE
}
unsafe extern "C" fn open_button(_: Obj, _: Obj) {
    if let Some(wing)=media::wings::usage_under_pointer(){usage::popover::open(wing);return;}
    if let Some(u) = ui() {
        set_open(u, true);
    }
}
unsafe extern "C" fn close_button(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        set_open(u, false);
    }
}
unsafe extern "C" fn quit(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        mirror::visible(false);
        g_application_quit(u.app);
    }
}
unsafe extern "C" fn key(_: Obj, e: Obj, _: Obj) -> Int {
    if ui().is_some_and(|u| u.cleaner.press(e)) {
        return TRUE;
    }
    let mut code = 0;
    if gdk_event_get_keyval(e,&mut code)==FALSE{return FALSE;}
    if ui().is_some_and(|u|shelf_ui::selection::key(u,e,code)){return TRUE;}
    if code == ESCAPE {
        if let Some(u) = ui() {
            set_open(u, false);
        }
        return TRUE;
    }
    FALSE
}
unsafe extern "C" fn activate(app: Obj, _: Obj) {
    premium::start();
    if let Some(u) = ui() {
        if media::lyrics::fullscreen::close() { return; }
        gtk_window_present(u.window);
        set_open(u, !u.expanded.get());
        return;
    }
    let window = gtk_application_window_new(app);
    gtk_window_set_title(window, cs("Notch").as_ptr());
    gtk_window_set_decorated(window, FALSE);
    gtk_window_set_resizable(window, FALSE);
    gtk_window_set_type_hint(
        window,
        if x11_monitor(window).is_some() {
            DOCK
        } else {
            UTILITY
        },
    );
    gtk_window_set_skip_taskbar_hint(window, TRUE);
    gtk_window_set_skip_pager_hint(window, TRUE);
    gtk_window_set_keep_above(window, TRUE);
    gtk_window_stick(window);
    let screen = gtk_widget_get_screen(window);
    let visual = gdk_screen_get_rgba_visual(screen);
    if !visual.is_null() {
        gtk_widget_set_visual(window, visual);
    }
    name(window, "notch-window");
    let css = gtk_css_provider_new();
    gtk_css_provider_load_from_data(css, cs(include_str!("notch.css")).as_ptr(), -1, null_mut());
    gtk_style_context_add_provider_for_screen(screen, css, CSS_PRIORITY);
    g_object_unref(css);
    let root = gtk_box_new(VERTICAL, 0);
    name(root, "notch");
    signal!(root, "draw", shape::draw);
    signal!(window, "size-allocate", shape::allocate);
    gtk_container_add(window, root);
    let closed = gtk_button_new();
    name(closed, "handle");
    language::tooltip(closed, "Expand Notch");
    let handle = gtk_label_new(null());
    let wings = media::wings::make(handle);
    displays::remember(wings);
    gtk_container_add(closed, wings);
    pack(root, closed, true);
    signal!(closed, "clicked", open_button);
    let cleaner = cleaner::Cleaner::new(root);
    let welcome = welcome::Card::new(root);
    let header = gtk_box_new(HORIZONTAL, HEADER_GAP);
    name(header, "header");
    let tabs = gtk_box_new(HORIZONTAL, HEADER_GAP);
    name(tabs, "navigation");
    gtk_widget_set_valign(tabs, ALIGN_CENTER);
    pack(header, tabs, false);
    let title = gtk_label_new(null());
    name(title, "focus-completion");
    pack(header, title, true);
    pack(header, mascot::widget(true), false);
    let tools = gtk_box_new(HORIZONTAL, HEADER_GAP);
    name(tools, "tools");
    gtk_widget_set_valign(tools, ALIGN_CENTER);
    pack(header, tools, false);
    pack(root, header, false);

    let music_button = tab_button(tabs, "emblem-music-symbolic", "Music");
    let files = shelf_ui::Panel::new(tabs, root, window);
    let mirror_button = tab_button(tabs, "camera-web-symbolic", "Mirror");
    let sound_button = tab_button(tabs, "audio-volume-high-symbolic", "Sound");
    let system_button = tab_button(tabs, "power-profile-performance-symbolic", "System");
    let calendar_button = tab_button(tabs, "x-office-calendar-symbolic", "Calendar");
    let calendar = calendar::Panel::new();
    let system = system::Panel::new();
    pack(root, system.widget, true);
    pack(root, sound::make(), true);
    pack(root, mirror::make(), true);
    let awake_button = awake::make(tools, app, window);
    let focus_button = focus::make(tools, handle, title, closed);
    let player = media::make(tools);
    let ai=usage::tab::View::new(tabs,root);
    let projects=projects::Panel::new(tabs,root);
    let opening = opening::Opening::new(
        tools,
        tabs,
        [awake_button, focus_button],
        [music_button, files.button, mirror_button, sound_button, system_button, calendar_button, ai.button, projects.button],
    );
    let content = gtk_box_new(HORIZONTAL, 0);
    name(content, "media-agenda");
    let divider = gtk_separator_new(VERTICAL);
    name(divider, "agenda-divider");
    pack(content, player, true);
    pack(content, divider, false);
    pack(content, calendar.widget, true);
    pack(root, content, true);

    if x11_monitor(window).is_none() {
        media::wings::input::register(app);
        fullscreen::register(app);
        displays::register(app);
        let action = g_simple_action_new(cs(PANEL_HEIGHT_ACTION).as_ptr(), INT32_TYPE.as_ptr());
        signal!(action, "activate", panel_height_changed);
        g_action_map_add_action(app, action);
        g_object_unref(action);
    }
    let placement_action = g_simple_action_new_stateful(
        cs(PLACEMENT_ACTION).as_ptr(), null_mut(), g_variant_new_string(cs(PRIMARY_DISPLAY).as_ptr()),
    );
    g_simple_action_set_enabled(placement_action, FALSE);
    g_action_map_add_action(app, placement_action);
    g_object_unref(placement_action);
    let live = live::Panel::new(root, tabs, app);
    let chirp = chirp::Panel::new(root,tabs);
    let push = push::Panel::new(root);
    push::register(app);
    let u = Box::leak(Box::new(Ui {
        chirp,
        ai,
        projects,
        push,
        live,
        placement_action,
        panel_height: Cell::new(0),
        cleaner,
        welcome,
        opening,
        tab: Cell::new(Tab::Media),
        system,
        music_button,
        system_button,
        sound_button,
        calendar,
        calendar_button,
        content,
        player,
        divider,
        mirror_button,
        files,
        app,
        window,
        root,
        header,
        closed,
        expanded: Cell::new(false),
        width: Cell::new(CLOSED.0),
        display_anchor: Cell::new(None),
        display_timer: Cell::new(0),
        motion: Cell::new(Motion {
            start: Instant::now(),
            from: CLOSED,
            to: CLOSED,
        }),
        animation: Cell::new(0),
        leave: Cell::new(0),
    }));
    UI.set(u);
    usage::start();
    network::start();
    pet::restore();
    media::wings::glow::initialize(window);
    let pointer = gtk_event_controller_motion_new(window);
    gtk_event_controller_set_propagation_phase(pointer, GTK_PHASE_CAPTURE);
    signal!(pointer, "enter", opening::enter);
    signal!(pointer, "motion", opening::motion);
    signal!(pointer, "leave", left);
    g_object_set_data_full(
        window,
        cs("notch-pointer").as_ptr(),
        pointer,
        Some(g_object_unref),
    );
    signal!(screen, "monitors-changed", screen_changed);
    signal!(screen, "size-changed", screen_changed);
    signal!(window, "configure-event", configured);
    signal!(window, "key-press-event", key);
    signal!(window, "key-release-event", cleaner::release);
    signal!(window, "grab-broken-event", cleaner::broken);
    gtk_widget_show_all(root);
    gtk_widget_hide(u.cleaner.card);
    gtk_widget_hide(u.welcome.card);
    gtk_widget_hide(u.push.widget);
    u.live.display(false);
    u.chirp.display(false);
    u.ai.display(false);
    u.projects.display(false);

    gtk_widget_hide(header);
    gtk_widget_hide(content);
    media::visible(false, true);
    u.files.initialize(u);
    u.system.display(false);
    sound::visible(false);
    u.calendar.display(false);
    mirror::visible(false);
    apply_display_mode(u);
    size(u, closed_size(window));
    gtk_widget_show(window);
    fullscreen::start(u);
    adjust_x(u);
    if std::env::args_os()
        .skip(1)
        .any(|arg| arg == TOGGLE_ARGUMENT)
    {
        set_open(u, true);
    } else {
        u.welcome.launch();
    }
}
fn main() {
    if usage::cli() {return;}
    if let Some(status) = live::run() {
        std::process::exit(status);
    }
    if let Some(status)=push::run(){std::process::exit(status);}
    unsafe {
        g_set_prgname(cs("notch").as_ptr());
        g_set_application_name(cs("Notch").as_ptr());
        let app = gtk_application_new(cs(APP_ID).as_ptr(), 0);
        signal!(app, "activate", activate);
        signal!(app,"shutdown",awake::shutdown);
        let status = g_application_run(app, 0, null_mut());
        usage::stop();
        network::shutdown();
        media::sleep::shutdown();
        g_object_unref(app);
        std::process::exit(status);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn agenda_stacks_on_narrow_monitors() {
        assert_eq!(agenda_size(1920), (620, 184));
        assert_eq!(agenda_size(619), (460, 300));
        assert_eq!(agenda_size(400), (400, 300));
    }
    #[test]
    fn placement_uses_monitor_origin() {
        let r = Rectangle {
            x: -1920,
            y: 32,
            width: 1920,
            height: 1048,
        };
        assert_eq!(centered(r, 400), (-1160, 32));
    }
    #[test]
    fn collapsed_notch_fits_the_top_panel() {
        let screen = Rectangle {
            x: 0,
            y: -100,
            width: 1152,
            height: 717,
        };
        let work = Rectangle { y: -73, ..screen };
        assert_eq!(collapsed_height(screen, work), 27);
        assert_eq!(collapsed_height(screen, screen), CLOSED.1);
    }
    #[test]
    fn animation_clamps_and_reverses() {
        let m = Motion {
            start: Instant::now(),
            from: OPEN,
            to: CLOSED,
        };
        assert_eq!(tween(m, Duration::ZERO), OPEN);
        assert_eq!(tween(m, ANIMATION_TIME * 2), CLOSED);
        assert!(tween(m, ANIMATION_TIME / 2).0 < CLOSED.0 + (OPEN.0 - CLOSED.0) / 2);
    }
}
