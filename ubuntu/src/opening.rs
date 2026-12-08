use crate::{cancel, cs, gtk::*, icon, info, pack, set_open, shelf::state_file, ui};
use std::cell::Cell;
use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

const FILE: &str = "notch/open-mode";
const TICK_MS: u32 = 32;
const DWELL: Duration = Duration::from_millis(120);
const MAX_DWELL: Duration = Duration::from_millis(450);
const SLOW: f64 = 320.;
const MEDIUM: f64 = 900.;
const CHOICES: [(&str, &str, Option<u32>); 6] = [
    ("smart", "Smart hover", None),
    ("instant", "Open immediately", Some(0)),
    ("150ms", "Hover for 0.15 seconds", Some(150)),
    ("300ms", "Hover for 0.3 seconds", Some(300)),
    ("500ms", "Hover for 0.5 seconds", Some(500)),
    ("click", "Click only", None),
];
const SMART: usize = 0;

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_menu_button_new() -> Obj;
    fn gtk_menu_button_set_popup(button: Obj, menu: Obj);
    fn gtk_menu_new() -> Obj;
    fn gtk_menu_shell_append(menu: Obj, item: Obj);
    fn gtk_radio_menu_item_new_with_label_from_widget(group: Obj, label: Str) -> Obj;
    fn gtk_check_menu_item_set_active(item: Obj, active: Int);
    fn gtk_check_menu_item_get_active(item: Obj) -> Int;
    fn gtk_widget_get_visible(w: Obj) -> Int;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_file_set_contents(path: Str, data: Str, len: isize, error: *mut Obj) -> Int;
}
pub(super) struct Opening {
    menu: Obj,
    rows: [Obj; CHOICES.len()],
    mode: Cell<usize>,
    timer: Cell<UInt>,
    entered: Cell<Instant>,
    position: Cell<(f64, f64)>,
    sample: Cell<(Instant, f64, f64)>,
}
impl Opening {
    pub unsafe fn new(header: Obj) -> Self {
        let mode = state_file(FILE)
            .ok()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| CHOICES.iter().position(|(key, _, _)| *key == s.trim()))
            .unwrap_or(SMART);
        let button = gtk_menu_button_new();
        gtk_button_set_image(button, icon("preferences-system-symbolic", 16));
        info(button, "Opening behavior");
        pack(header, button, false);
        let menu = gtk_menu_new();
        let mut group = null_mut();
        let rows = CHOICES.map(|(_, title, _)| {
            let item = gtk_radio_menu_item_new_with_label_from_widget(group, cs(title).as_ptr());
            group = item;
            gtk_menu_shell_append(menu, item);
            gtk_widget_show(item);
            signal!(item, "toggled", selected);
            item
        });
        gtk_check_menu_item_set_active(rows[mode], TRUE);
        gtk_menu_button_set_popup(button, menu);
        let now = Instant::now();
        Self {
            menu,
            rows,
            mode: Cell::new(mode),
            timer: Cell::new(0),
            entered: Cell::new(now),
            position: Cell::new((0., 0.)),
            sample: Cell::new((now, 0., 0.)),
        }
    }
    pub unsafe fn menu_open(&self) -> bool {
        gtk_widget_get_visible(self.menu) != FALSE
    }
    pub unsafe fn stop(&self) {
        cancel(&self.timer)
    }
}
unsafe extern "C" fn selected(item: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    if gtk_check_menu_item_get_active(item) == FALSE {
        return;
    }
    let Some(mode) = u.opening.rows.iter().position(|&row| row == item) else {
        return;
    };
    u.opening.mode.set(mode);
    if let Ok(path) = state_file(FILE) {
        if let Some(parent) = path.parent() {
            if fs::create_dir_all(parent).is_err() {
                return;
            }
        }
        if let Ok(path) = CString::new(path.as_os_str().as_bytes()) {
            g_file_set_contents(path.as_ptr(), cs(CHOICES[mode].0).as_ptr(), -1, null_mut());
        }
    }
}
pub unsafe extern "C" fn enter(_: Obj, x: f64, y: f64, _: Obj) {
    let Some(u) = ui() else { return };
    cancel(&u.leave);
    let o = &u.opening;
    o.stop();
    if u.expanded.get() {
        return;
    }
    let mode = o.mode.get();
    let now = Instant::now();
    o.entered.set(now);
    o.sample.set((now, x, y));
    o.position.set((x, y));
    match CHOICES[mode].2 {
        Some(0) => set_open(u, true),
        Some(delay) => o.timer.set(g_timeout_add(delay, check, null_mut())),
        None if mode == SMART => o.timer.set(g_timeout_add(TICK_MS, check, null_mut())),
        _ => {}
    }
}
pub unsafe extern "C" fn motion(_: Obj, x: f64, y: f64, _: Obj) {
    if let Some(u) = ui() {
        u.opening.position.set((x, y))
    }
}
fn intent(dwell: Duration, speed: f64) -> bool {
    speed < SLOW || (dwell >= DWELL && speed < MEDIUM) || dwell >= MAX_DWELL
}
unsafe extern "C" fn check(_: Obj) -> Int {
    let Some(u) = ui() else { return FALSE };
    let o = &u.opening;
    let now = Instant::now();
    let (x, y) = o.position.get();
    let (at, px, py) = o.sample.replace((now, x, y));
    let speed = (x - px).hypot(y - py) / (now - at).as_secs_f64();
    if o.mode.get() == SMART && !intent(now - o.entered.get(), speed) {
        return TRUE;
    }
    o.timer.set(0);
    set_open(u, true);
    FALSE
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smart_hover_waits_for_a_fast_pass_and_opens_on_dwell() {
        assert!(!intent(Duration::from_millis(32), 1200.));
        assert!(intent(Duration::from_millis(32), 200.));
        assert!(intent(DWELL, 600.));
        assert!(intent(MAX_DWELL, 1200.));
    }
}
