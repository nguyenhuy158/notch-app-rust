mod pulse;
pub(crate) mod headphones;

use self::pulse::{Change, Connection, Device, Kind, Mixer, MAX_PERCENT};
use crate::language::{self, text};
use crate::{button, gtk::*, icon, info, name, pack};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};

const COLUMN_SPACING: Int = 10;
const SLIDER_HEIGHT: Int = 46;
const DEVICE_ICON: &str = "audio-volume-high-symbolic";
const MIC_ICON: &str = "audio-input-microphone-symbolic";
const APP_ICON: &str = "audio-x-generic-symbolic";
const MUTE_ICON: &str = "audio-volume-muted-symbolic";
const LABEL_LIMIT: Int = 16;
const ELLIPSIZE_END: Int = 3;
const AUTOMATIC: Int = 1;
const NEVER: Int = 2;

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_menu_button_new() -> Obj;
    fn gtk_menu_button_set_popup(button: Obj, menu: Obj);
    fn gtk_menu_new() -> Obj;
    fn gtk_menu_item_new_with_label(s: Str) -> Obj;
    fn gtk_menu_shell_append(menu: Obj, item: Obj);
    fn gtk_widget_get_mapped(w: Obj) -> Int;
    fn gtk_widget_destroy(w: Obj);
    fn gtk_widget_set_sensitive(w: Obj, enabled: Int);
    fn gtk_scrolled_window_new(h: Obj, v: Obj) -> Obj;
    fn gtk_scrolled_window_set_policy(w: Obj, h: Int, v: Int);
    fn gtk_separator_new(direction: Int) -> Obj;
    fn gtk_label_set_text(w: Obj, t: Str);
    fn gtk_label_set_ellipsize(w: Obj, mode: Int);
    fn gtk_label_set_max_width_chars(w: Obj, n: Int);
    fn gtk_scale_new_with_range(direction: Int, min: f64, max: f64, step: f64) -> Obj;
    fn gtk_scale_set_draw_value(w: Obj, draw: Int);
    fn gtk_range_set_inverted(w: Obj, inverted: Int);
    fn gtk_range_get_value(w: Obj) -> f64;
    fn gtk_range_set_value(w: Obj, value: f64);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(f: Idle, data: Obj) -> UInt;
}

struct Column {
    root: Obj,
    mute: Obj,
    slide: Obj,
    level: Obj,
    reset: Obj,
    id: String,
    kind: Kind,
    muted: Cell<bool>,
}
struct Panel {
    root: Obj,
    menu_button: Obj,
    menu_label: Obj,
    menu: Cell<Obj>,
    devices: Obj,
    apps: Obj,
    note: Obj,
    columns: RefCell<Vec<Column>>,
    state: RefCell<Option<Mixer>>,
    connection: RefCell<Option<Connection>>,
    updating: Cell<bool>,
    generation: Cell<u64>,
    available: Cell<bool>,
}
thread_local! {static PANEL:Cell<*const Panel>=const{Cell::new(null())};}
fn panel() -> Option<&'static Panel> {
    unsafe { PANEL.get().as_ref() }
}
fn dispatch(change: Change) {
    if let Some(p) = panel() {
        if !p.updating.get() {
            if let Some(worker) = p.connection.borrow().as_ref() {
                worker.apply(change);
            }
        }
    }
}
unsafe extern "C" fn slide(w: Obj, _: Obj) {
    if let Some(p) = panel() {
        if p.updating.get() {
            return;
        }
        if let Some(c) = p.columns.borrow().iter().find(|c| c.slide == w) {
            let percent = gtk_range_get_value(w).round() as u32;
            gtk_label_set_text(c.level, cs(&format!("{percent}%")).as_ptr());
            dispatch(Change::Volume(c.kind, c.id.clone(), percent));
        }
    }
}
unsafe extern "C" fn click(w: Obj, _: Obj) {
    if let Some(p) = panel() {
        if let Some(c) = p
            .columns
            .borrow()
            .iter()
            .find(|c| c.mute == w || c.reset == w)
        {
            if c.reset == w {
                dispatch(Change::Volume(c.kind, c.id.clone(), MAX_PERCENT));
                if c.muted.get() {
                    dispatch(Change::Mute(c.kind, c.id.clone(), false));
                }
            } else {
                dispatch(Change::Mute(c.kind, c.id.clone(), !c.muted.get()));
            }
        }
    }
}
unsafe fn col(parent: Obj, kind: Kind, d: &Device) -> Column {
    let root = gtk_box_new(VERTICAL, 0);
    let mute = button(
        icon_name(kind, false),
        &format!("{} {}", text("Mute"), d.label),
    );
    pack(root, mute, false);
    let slide_widget = gtk_scale_new_with_range(VERTICAL, 0., f64::from(MAX_PERCENT), 1.);
    gtk_scale_set_draw_value(slide_widget, FALSE);
    gtk_range_set_inverted(slide_widget, TRUE);
    gtk_widget_set_size_request(slide_widget, -1, SLIDER_HEIGHT);
    let volume = if language::vietnamese() {
        format!("Âm lượng {}", d.label)
    } else {
        format!("{} volume", d.label)
    };
    info(slide_widget, &volume);
    signal!(slide_widget, "value-changed", slide);
    pack(root, slide_widget, true);
    let footer = gtk_box_new(HORIZONTAL, 0);
    let level = gtk_label_new(null());
    name(level, "sound-level");
    pack(footer, level, true);
    let mut reset = null_mut();
    if kind == Kind::App {
        let reset_label = if language::vietnamese() {
            format!("Đặt lại {} về 100%", d.label)
        } else {
            format!("Reset {} to 100%", d.label)
        };
        reset = button("edit-undo-symbolic", &reset_label);
        name(reset, "sound-reset");
        gtk_button_set_image(reset, icon("edit-undo-symbolic", 10));
        signal!(reset, "clicked", click);
        pack(footer, reset, false);
    }
    pack(root, footer, false);
    let label = gtk_label_new(
        cs(match kind {
            Kind::Output => text("Output"),
            Kind::Input => text("Mic"),
            Kind::App => &d.label,
        })
        .as_ptr(),
    );
    name(label, "sound-label");
    gtk_label_set_ellipsize(label, ELLIPSIZE_END);
    gtk_label_set_max_width_chars(label, LABEL_LIMIT);
    pack(root, label, false);
    signal!(mute, "clicked", click);
    pack(parent, root, false);
    gtk_widget_show_all(root);
    Column {
        root,
        mute,
        slide: slide_widget,
        level,
        reset,
        id: d.id.clone(),
        kind,
        muted: Cell::new(false),
    }
}
fn icon_name(kind: Kind, muted: bool) -> &'static str {
    match (kind, muted) {
        (Kind::Input, true) => "microphone-sensitivity-muted-symbolic",
        (_, true) => MUTE_ICON,
        (Kind::Input, false) => MIC_ICON,
        (Kind::Output, false) => DEVICE_ICON,
        (Kind::App, false) => APP_ICON,
    }
}
struct Choice(Kind, String);
unsafe extern "C" fn destroy_choice(item: Obj, _: Obj) {
    drop(Box::from_raw(item.cast::<Choice>()));
}
unsafe extern "C" fn choose(_: Obj, item: Obj) {
    let Choice(kind, id) = &*item.cast::<Choice>();
    dispatch(Change::Select(*kind, id.clone()));
}
unsafe fn menu(p: &Panel, m: &Mixer) {
    let menu = gtk_menu_new();
    for (kind, title, devices, active) in [
        (Kind::Output, "Output", &m.outputs, &m.default_output),
        (Kind::Input, "Input", &m.inputs, &m.default_input),
    ] {
        let header = gtk_menu_item_new_with_label(cs(text(title)).as_ptr());
        gtk_widget_set_sensitive(header, FALSE);
        gtk_menu_shell_append(menu, header);
        for d in devices {
            let text = if &d.id == active {
                format!("✓ {}", d.label)
            } else {
                format!("    {}", d.label)
            };
            let item = gtk_menu_item_new_with_label(cs(&text).as_ptr());
            let choice = Box::into_raw(Box::new(Choice(kind, d.id.clone()))).cast();
            g_signal_connect_data(
                item,
                cs("activate").as_ptr(),
                Some(std::mem::transmute::<*const (), Callback>(
                    choose as *const (),
                )),
                choice,
                Some(destroy_choice),
                0,
            );
            gtk_menu_shell_append(menu, item);
        }
    }
    gtk_widget_show_all(menu);
    gtk_menu_button_set_popup(p.menu_button, menu);
    p.menu.set(menu);
}
fn device_list(devices: &[Device]) -> Vec<(&str, &str)> {
    devices
        .iter()
        .map(|d| (d.id.as_str(), d.label.as_str()))
        .collect()
}
unsafe fn render(p: &Panel, new: Option<Mixer>) {
    let available = new.is_some();
    p.available.set(available);
    let m = new.unwrap_or_default();
    let old = p.state.borrow();
    let devices_changed = old.as_ref().map_or(true, |o| {
        o.default_output != m.default_output
            || o.default_input != m.default_input
            || device_list(&o.outputs) != device_list(&m.outputs)
            || device_list(&o.inputs) != device_list(&m.inputs)
    });
    let output = m.outputs.iter().find(|d| d.id == m.default_output);
    let input = m.inputs.iter().find(|d| d.id == m.default_input);
    let columns = output
        .map(|d| (Kind::Output, d))
        .into_iter()
        .chain(input.map(|d| (Kind::Input, d)))
        .chain(m.apps.iter().map(|d| (Kind::App, d)))
        .collect::<Vec<_>>();
    p.updating.set(true);
    if devices_changed {
        menu(p, &m);
        gtk_label_set_text(
            p.menu_label,
            cs(output.map_or(text("Audio devices"), |d| &d.label)).as_ptr(),
        );
        gtk_widget_set_sensitive(
            p.menu_button,
            (!m.outputs.is_empty() || !m.inputs.is_empty()) as Int,
        );
    }
    let rebuild = devices_changed
        || old
            .as_ref()
            .map_or(true, |o| device_list(&o.apps) != device_list(&m.apps));
    drop(old);
    let mut widgets = p.columns.borrow_mut();
    if rebuild {
        for widget in widgets.drain(..) {
            gtk_widget_destroy(widget.root);
        }
        for (k, d) in &columns {
            widgets.push(col(if *k == Kind::App { p.apps } else { p.devices }, *k, d));
        }
    }
    for (c, (_, d)) in widgets.iter().zip(columns) {
        let previous = c.muted.replace(d.muted);
        if rebuild || previous != d.muted {
            gtk_button_set_image(c.mute, icon(icon_name(c.kind, d.muted), 16));
            info(
                c.mute,
                &format!(
                    "{} {}",
                    text(if d.muted { "Unmute" } else { "Mute" }),
                    d.label
                ),
            );
        }
        gtk_range_set_value(c.slide, f64::from(d.volume.min(MAX_PERCENT)));
        gtk_label_set_text(
            c.level,
            cs(&if d.muted {
                text("Off").to_owned()
            } else {
                format!("{}%", d.volume)
            })
            .as_ptr(),
        );
        if !c.reset.is_null() {
            gtk_widget_set_visible(c.reset, (d.muted || d.volume != MAX_PERCENT) as Int);
        }
    }
    gtk_label_set_text(
        p.note,
        cs(text(if available {
            "No app is playing audio."
        } else {
            "Audio service unavailable."
        }))
        .as_ptr(),
    );
    gtk_widget_set_visible(p.note, m.apps.is_empty() as Int);
    *p.state.borrow_mut() = Some(m);
    p.updating.set(false);
}
unsafe extern "C" fn deliver(data: Obj) -> Int {
    let (epoch, state) = *Box::from_raw(data.cast::<(u64, Option<Mixer>)>());
    if let Some(p) = panel() {
        if p.generation.get() == epoch {
            render(p, state);
        }
    }
    FALSE
}
pub unsafe fn make() -> Obj {
    let root = gtk_box_new(VERTICAL, 0);
    name(root, "sound");
    let top = gtk_box_new(HORIZONTAL, 0);
    let menu_button = gtk_menu_button_new();
    language::tooltip(menu_button, "Choose audio devices");
    let menu_face = gtk_box_new(HORIZONTAL, 5);
    pack(menu_face, icon(DEVICE_ICON, 14), false);
    let menu_label = gtk_label_new(cs("Audio devices").as_ptr());
    gtk_label_set_ellipsize(menu_label, ELLIPSIZE_END);
    gtk_label_set_max_width_chars(menu_label, 36);
    pack(menu_face, menu_label, false);
    pack(menu_face, icon("pan-down-symbolic", 10), false);
    gtk_container_add(menu_button, menu_face);
    pack(top, menu_button, false);
    pack(root, top, false);
    let body = gtk_box_new(HORIZONTAL, COLUMN_SPACING);
    let devices = gtk_box_new(HORIZONTAL, COLUMN_SPACING);
    pack(body, devices, false);
    pack(body, gtk_separator_new(VERTICAL), false);
    let note = gtk_label_new(cs("Connecting to audio service…").as_ptr());
    name(note, "sound-note");
    pack(body, note, false);
    let scroll = gtk_scrolled_window_new(null_mut(), null_mut());
    gtk_scrolled_window_set_policy(scroll, AUTOMATIC, NEVER);
    let apps = gtk_box_new(HORIZONTAL, COLUMN_SPACING);
    gtk_container_add(scroll, apps);
    pack(body, scroll, true);
    pack(root, body, true);
    PANEL.set(Box::leak(Box::new(Panel {
        root,
        devices,
        apps,
        menu_button,
        menu_label,
        menu: Cell::new(null_mut()),
        note,
        columns: RefCell::default(),
        state: RefCell::default(),
        connection: RefCell::default(),
        updating: Cell::new(false),
        generation: Cell::new(0),
        available: Cell::new(false),
    })));
    root
}
pub unsafe fn language_changed() {
    let Some(p) = panel() else { return };
    let cached = p.state.borrow_mut().take();
    if let Some(mixer) = cached {
        render(p, p.available.get().then_some(mixer));
    } else {
        gtk_label_set_text(p.menu_label, cs(text("Audio devices")).as_ptr());
        gtk_label_set_text(p.note, cs(text("Connecting to audio service…")).as_ptr());
    }
}
pub unsafe fn menu_open() -> bool {
    panel().is_some_and(|p| !p.menu.get().is_null() && gtk_widget_get_mapped(p.menu.get()) != FALSE)
}
pub unsafe fn visible(visible: bool) {
    let Some(p) = panel() else { return };
    gtk_widget_set_visible(p.root, visible as Int);
    if p.connection.borrow().is_some() == visible {
        return;
    }
    let epoch = p.generation.get().wrapping_add(1);
    p.generation.set(epoch);
    if visible {
        *p.connection.borrow_mut() = Some(Connection::open(move |state| {
            let message = Box::new((epoch, state));
            g_idle_add(deliver, Box::into_raw(message).cast());
        }));
    } else {
        p.connection.borrow_mut().take();
    }
}

pub(crate) use pulse::{Connection as OutputWatch,Device as OutputDevice};
pub(crate) fn watch_output(update:impl FnMut(Option<OutputDevice>)+Send+'static)->OutputWatch {
    Connection::output(update)
}
