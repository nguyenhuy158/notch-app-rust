use super::*;
use crate::shelf::state_file;
use std::{fs, time::Duration};

mod guide;
mod stroke;
const COMPLETE: &str = "notch/onboarded";
const LAUNCH: &str = "notch/welcome-on-launch";
const SKIN: &str = "notch/player-skin";
const ON: &str = "on";
const OFF: &str = "off";
const LAUNCH_MS: UInt = 700;
const CLOSE_MS: UInt = 6800;
const HOLD_MS: UInt = 500;
const PEN_MS: u128 = 2100;
const FRAME_MS: UInt = 16;
pub(super) const SIZE: (Int, Int) = (360, 170);
const ART_SIZE: (Int, Int) = (168, 73);
const GAP: Int = 5;
const TOGGLE: &str = "Show welcome on launch";
const REPLAY: &str = "Replay welcome";
const GUIDE: &str = "Setup guide…";
const TITLE: &str = "Welcome to Notch";
const START: &str = "Get Started";
extern "C" {
    fn gtk_button_new_with_label(s: Str) -> Obj;
    fn gtk_button_set_label(w: Obj, s: Str);
    fn gtk_widget_set_halign(w: Obj, align: Int);
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_widget_get_pointer(w: Obj, x: *mut Int, y: *mut Int);
    fn gtk_widget_set_opacity(w: Obj, v: f64);
    fn gtk_check_menu_item_new_with_label(s: Str) -> Obj;
    fn gtk_menu_item_new_with_label(s: Str) -> Obj;
    fn gtk_check_menu_item_get_active(w: Obj) -> Int;
    fn gtk_check_menu_item_set_active(w: Obj, value: Int);
    fn gtk_menu_shell_append(menu: Obj, w: Obj);
}
fn value(key: &str) -> Option<String> {
    state_file(key)
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
}
fn first_run() -> bool {
    let done = value(COMPLETE).is_some_and(|s| s.trim() == ON);
    let legacy = [SKIN, language::FILE]
        .iter()
        .any(|k| state_file(k).is_ok_and(|p| p.exists()));
    if legacy && !done {
        opening::save_choice(COMPLETE, ON);
    }
    !done && !legacy
}
fn launch_enabled() -> bool {
    value(LAUNCH).as_deref().map(str::trim) != Some(OFF)
}
pub(super) struct Card {
    pub card: Obj,
    art: Obj,
    title: Obj,
    start: Obj,
    began: Cell<Option<Instant>>,
    frame: Cell<UInt>,
    timeout: Cell<UInt>,
    pending: Cell<UInt>,
    first: Cell<bool>,
}
impl Card {
    pub unsafe fn new(root: Obj) -> Self {
        let card = gtk_box_new(VERTICAL, GAP);
        name(card, "welcome-card");
        gtk_widget_set_valign(card, ALIGN_CENTER);
        let art = gtk_drawing_area_new();
        gtk_widget_set_size_request(art, ART_SIZE.0, ART_SIZE.1);
        gtk_widget_set_halign(art, ALIGN_CENTER);
        signal!(art, "draw", stroke::draw);
        let title = gtk_label_new(null());
        language::label(title, TITLE);
        let start = gtk_button_new_with_label(cs(language::text(START)).as_ptr());
        gtk_widget_set_halign(start, ALIGN_CENTER);
        signal!(start, "clicked", started);
        for child in [art, title, start] {
            pack(card, child, false);
        }
        pack(root, card, true);
        Self {
            card,
            art,
            title,
            start,
            began: Cell::new(None),
            frame: Cell::new(0),
            timeout: Cell::new(0),
            pending: Cell::new(0),
            first: Cell::new(false),
        }
    }
    pub fn showing(&self) -> bool {
        self.began.get().is_some()
    }
    pub unsafe fn launch(&self) {
        self.first.set(first_run());
        if self.first.get() || launch_enabled() {
            self.pending
                .set(g_timeout_add(LAUNCH_MS, launch, null_mut()));
        }
    }
    pub unsafe fn interrupt(&self, u: &Ui) {
        cancel(&self.pending);
        if !self.showing() {
            return;
        }
        self.began.set(None);
        cancel(&self.frame);
        cancel(&self.timeout);
        gtk_widget_hide(self.card);
        u.push.visibility(u);
        size(u, closed_size(u.window));
    }
    unsafe fn show(&self, u: &Ui) {
        if u.cleaner.showing() || u.push.size().is_some() {
            return;
        }
        set_open(u, false);
        cancel(&u.animation);
        u.opening.stop();
        cancel(&u.leave);
        self.began.set(Some(Instant::now()));
        use media::skin::Skin;
        for (key, skin) in [
            ("welcome-pixel", Skin::Pixel),
            ("welcome-cassette", Skin::Cassette),
            ("welcome-paint", Skin::VanGogh),
        ] {
            shelf_ui::class(self.card, key, media::current_skin() == skin);
        }
        gtk_button_set_label(self.start, cs(language::text(START)).as_ptr());
        gtk_widget_set_opacity(self.title, 0.);
        gtk_widget_set_opacity(self.start, 0.);
        u.push.visibility(u);
        gtk_widget_show_all(self.card);
        size(u, SIZE);
        self.frame.set(g_timeout_add(FRAME_MS, frame, null_mut()));
        self.timeout.set(g_timeout_add(CLOSE_MS, close, null_mut()));
    }
    unsafe fn finish(&self, u: &Ui) {
        self.interrupt(u);
        if self.first.get() {
            guide::show(null_mut(), null_mut());
        }
    }
}
unsafe extern "C" fn launch(_: Obj) -> Int {
    if let Some(u) = ui() {
        u.welcome.pending.set(0);
        if !u.expanded.get() {
            u.welcome.show(u);
        }
    }
    FALSE
}
unsafe extern "C" fn replay(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        u.welcome.first.set(first_run());
        u.welcome.show(u);
    }
}
unsafe extern "C" fn started(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        u.welcome.finish(u);
    }
}
unsafe extern "C" fn close(_: Obj) -> Int {
    if let Some(u) = ui() {
        let c = &u.welcome;
        c.timeout.set(0);
        let (mut x, mut y) = (0, 0);
        gtk_widget_get_pointer(c.card, &mut x, &mut y);
        if (0..gtk_widget_get_allocated_width(c.card)).contains(&x)
            && (0..gtk_widget_get_allocated_height(c.card)).contains(&y)
        {
            c.timeout.set(g_timeout_add(HOLD_MS, close, null_mut()));
        } else {
            c.finish(u);
        }
    }
    FALSE
}
unsafe extern "C" fn frame(_: Obj) -> Int {
    let Some(u) = ui() else { return FALSE };
    let c = &u.welcome;
    let Some(t) = c.began.get() else { return FALSE };
    let elapsed = t.elapsed().as_millis() as f64 / PEN_MS as f64;
    gtk_widget_queue_draw(c.art);
    gtk_widget_set_opacity(c.title, ((elapsed - 0.72) / 0.25).clamp(0., 1.));
    gtk_widget_set_opacity(c.start, ((elapsed - 0.85) / 0.15).clamp(0., 1.));
    if t.elapsed() >= Duration::from_millis(PEN_MS as u64) {
        c.frame.set(0);
        FALSE
    } else {
        TRUE
    }
}
unsafe extern "C" fn toggle(item: Obj, _: Obj) {
    let want = gtk_check_menu_item_get_active(item) != FALSE;
    if !opening::save_choice(LAUNCH, if want { ON } else { OFF }) && want != launch_enabled() {
        gtk_check_menu_item_set_active(item, launch_enabled() as Int);
    }
}
pub(super) unsafe fn settings(menu: Obj) {
    let toggle_item = gtk_check_menu_item_new_with_label(cs(TOGGLE).as_ptr());
    gtk_check_menu_item_set_active(toggle_item, launch_enabled() as Int);
    signal!(toggle_item, "toggled", toggle);
    let repeat = gtk_menu_item_new_with_label(cs(REPLAY).as_ptr());
    signal!(repeat, "activate", replay);
    let guide_item = gtk_menu_item_new_with_label(cs(GUIDE).as_ptr());
    signal!(guide_item, "activate", guide::show);
    for (item, key) in [(toggle_item, TOGGLE), (repeat, REPLAY), (guide_item, GUIDE)] {
        language::menu(item, key);
        gtk_menu_shell_append(menu, item);
        gtk_widget_show(item);
    }
}
