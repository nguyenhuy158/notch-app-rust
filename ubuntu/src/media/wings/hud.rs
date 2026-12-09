use super::{sync, wings};
use crate::{gtk::*, name, pack, sound};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
mod light;
pub(crate) const SETTING: &str = "Volume and brightness on the notch";
const FILE: &str = "notch/system-hud";
const OFF: &str = "off";
const ON: &str = "on";
const DURATION: UInt = 1600;
pub(super) const WIDTH: Int = 70;
const ICON: Int = 15;
const BAR: Int = 22;
const GAP: Int = 5;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Level {
    Volume(u32, bool),
    Display(u32),
    Keyboard(u32),
}
impl Level {
    fn value(self) -> u32 {
        match self {
            Self::Volume(_, true) => 0,
            Self::Volume(p, _) | Self::Display(p) | Self::Keyboard(p) => p,
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Self::Volume(0, _) | Self::Volume(_, true) => "audio-volume-muted-symbolic",
            Self::Volume(1..=33, false) => "audio-volume-low-symbolic",
            Self::Volume(34..=66, false) => "audio-volume-medium-symbolic",
            Self::Volume(..) => "audio-volume-high-symbolic",
            Self::Display(_) => "display-brightness-symbolic",
            Self::Keyboard(_) => "keyboard-brightness-symbolic",
        }
    }
}
thread_local! {
    static AUDIO: RefCell<Option<sound::OutputWatch>>=const{RefCell::new(None)};
    static LIGHT: RefCell<Option<light::Watch>>=const{RefCell::new(None)};
    static SHOW:Cell<Option<Level>>=const{Cell::new(None)};
    static TIMER:Cell<UInt>=const{Cell::new(0)};
    static GENERATION:Cell<u64>=const{Cell::new(0)};
    static ENABLED:Cell<Option<bool>>=const{Cell::new(None)};
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_label_set_text(w: Obj, s: Str);
    fn gtk_image_set_from_icon_name(w: Obj, s: Str, size: Int);
    fn gtk_progress_bar_new() -> Obj;
    fn gtk_progress_bar_set_fraction(w: Obj, fraction: f64);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(f: Idle, d: Obj) -> UInt;
}
pub(super) struct Widget {
    root: Obj,
    icon: Obj,
    bar: Obj,
    label: Obj,
}
impl Widget {
    pub(super) unsafe fn new(parent: Obj) -> Self {
        let root = gtk_box_new(HORIZONTAL, GAP);
        name(root, "level-hud");
        let icon = gtk_image_new_from_icon_name(null(), GTK_ICON_BUTTON);
        let bar = gtk_progress_bar_new();
        let label = gtk_label_new(null());
        gtk_widget_set_size_request(bar, BAR, -1);
        const ALIGN_CENTER: Int = 3;
        gtk_widget_set_valign(bar, ALIGN_CENTER);
        pack(root, icon, false);
        pack(root, bar, false);
        pack(root, label, false);
        pack(parent, root, true);
        Self {
            root,
            icon,
            bar,
            label,
        }
    }
    pub(super) unsafe fn render(&self, index: usize, value: Option<Level>) {
        gtk_widget_set_visible(self.root, value.is_some() as Int);
        if let Some(value) = value {
            let first = index == 0;
            use crate::media::skin::Skin;
            for (class, skin) in [
                ("pixel", Skin::Pixel),
                ("cassette", Skin::Cassette),
                ("vangogh", Skin::VanGogh),
            ] {
                crate::shelf_ui::class(self.root, class, crate::media::current_skin() == skin);
            }
            gtk_widget_set_visible(self.icon, first as Int);
            gtk_widget_set_visible(self.bar, (!first) as Int);
            gtk_widget_set_visible(self.label, (!first) as Int);
            if first {
                gtk_image_set_from_icon_name(self.icon, cs(value.icon()).as_ptr(), GTK_ICON_BUTTON);
                gtk_image_set_pixel_size(self.icon, ICON);
            } else {
                let label = if matches!(value, Level::Volume(_, true)) {
                    crate::language::text("Off").to_owned()
                } else {
                    format!("{}%", value.value())
                };
                gtk_label_set_text(self.label, cs(&label).as_ptr());
                gtk_progress_bar_set_fraction(self.bar, f64::from(value.value().min(100)) / 100.);
            }
        }
    }
}
pub(crate) fn enabled() -> bool {
    if let Some(on) = ENABLED.get() {
        return on;
    }
    let on = crate::shelf::state_file(FILE)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or(true, |s| s.trim() != OFF);
    ENABLED.set(Some(on));
    on
}
pub(crate) unsafe fn set_enabled(on: bool) -> bool {
    if !crate::opening::save_choice(FILE, if on { ON } else { OFF }) {
        return false;
    }
    ENABLED.set(Some(on));
    observe(wings().is_some_and(|w| w.collapsed.get()));
    true
}
pub(super) fn peek() -> Option<Level> {
    SHOW.get()
}
unsafe fn display(v: Option<Level>) {
    if SHOW.replace(v) != v {
        if let Some(w) = wings() {
            sync(w);
            crate::resize_closed();
        }
    }
}
unsafe extern "C" fn expire(_: Obj) -> Int {
    TIMER.set(0);
    display(None);
    FALSE
}
unsafe fn changed(v: Level) {
    if !enabled()
        || crate::fullscreen::hidden()
        || !wings().is_some_and(|w| w.collapsed.get() && !w.alert.get())
    {
        return;
    }
    TIMER.with(|t| crate::cancel(t));
    display(Some(v));
    TIMER.set(g_timeout_add(DURATION, expire, null_mut()));
}
unsafe extern "C" fn deliver(data: Obj) -> Int {
    let (id, value) = *Box::from_raw(data.cast::<(u64, Level)>());
    if id == GENERATION.get() {
        changed(value);
    }
    FALSE
}
pub(super) unsafe fn observe(closed: bool) {
    let on = closed && enabled();
    if on == AUDIO.with(|w| w.borrow().is_some()) {
        return;
    }
    let id = GENERATION.get().wrapping_add(1);
    GENERATION.set(id);
    if on {
        let mut old: Option<(String, u32, bool)> = None;
        let subscription = sound::watch_output(move |next| {
            if let (Some((_, old_gain, old_muted)), Some((_, gain, muted))) = (&old, &next) {
                if old_gain != gain || old_muted != muted {
                    let value = Level::Volume(*gain, *muted);
                    g_idle_add(deliver, Box::into_raw(Box::new((id, value))).cast());
                }
            }
            old = next;
        });
        AUDIO.with(|w| *w.borrow_mut() = Some(subscription));
        LIGHT.with(|w| *w.borrow_mut() = Some(light::Watch::new()));
    } else {
        AUDIO.with(|w| w.borrow_mut().take());
        LIGHT.with(|w| w.borrow_mut().take());
        TIMER.with(|t| crate::cancel(t));
        display(None);
    }
}
