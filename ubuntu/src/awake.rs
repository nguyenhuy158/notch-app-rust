mod apps;
mod inhibitor;
use crate::language::{self, text};
use inhibitor::Inhibitor;
mod power;
use crate::{cancel, gtk::*, icon, info, pack, shelf::state_file, shelf_ui, ui};
use std::{
    cell::{Cell, RefCell},
    ffi::CString,
    fs,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    ptr::{null, null_mut},
};
const PRESETS: [u32; 6] = [15, 30, 60, 120, 240, 480];
const MINUTE: u64 = 60;
const DEFAULT_END: &str = "18:00";
const FILE: &str = "notch/keep-awake";
const TITLE: &str = "Keep awake";
const OFF: &str = "Keep awake is off";
const ICON: &str = "caffeine-cup-empty-symbolic";
pub(crate) const ICON_FALLBACK: &str = "☕";
const IO_READABLE: Int = 1;
const SMALL_ICON: Int = 16;
const ACCEPT: Int = -3;
const CANCEL: Int = -6;
const GTK_WIN_POS_CENTER_ALWAYS: Int = 3;
const CLOCK_WIDTH: Int = 5;
const PROMPT: &str = "Until an app quits…";
const WARN_SECONDS: u64 = 2 * MINUTE;
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_menu_button_new() -> Obj;
    fn gtk_menu_button_set_popup(b: Obj, menu: Obj);
    fn gtk_menu_new() -> Obj;
    fn gtk_menu_item_new_with_label(s: Str) -> Obj;
    fn gtk_menu_item_set_label(w: Obj, s: Str);
    fn gtk_menu_item_set_submenu(w: Obj, popup: Obj);
    fn gtk_menu_shell_append(popup: Obj, w: Obj);
    fn gtk_check_menu_item_new_with_label(s: Str) -> Obj;
    fn gtk_check_menu_item_set_active(w: Obj, v: Int);
    fn gtk_check_menu_item_get_active(w: Obj) -> Int;
    fn gtk_dialog_new() -> Obj;
    fn gtk_dialog_get_content_area(dialog: Obj) -> Obj;
    fn gtk_dialog_add_button(dialog: Obj, s: Str, response: Int) -> Obj;
    fn gtk_window_set_position(window: Obj, position: Int);
    fn gtk_window_set_modal(window: Obj, modal: Int);
    fn gtk_window_set_transient_for(dialog: Obj, parent: Obj);
    fn gtk_entry_new() -> Obj;
    fn gtk_entry_set_text(w: Obj, text: Str);
    fn gtk_entry_get_text(w: Obj) -> Str;
    fn gtk_entry_set_width_chars(w: Obj, width: Int);
    fn gtk_widget_set_sensitive(w: Obj, on: Int);
    fn gtk_widget_get_mapped(w: Obj) -> Int;
    fn gtk_icon_theme_get_default() -> Obj;
    fn gtk_icon_theme_has_icon(theme: Obj, name: Str) -> Int;
    fn gtk_button_set_label(w: Obj, s: Str);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_unix_fd_add(
        fd: Int,
        condition: Int,
        cb: unsafe extern "C" fn(Int, Int, Obj) -> Int,
        data: Obj,
    ) -> UInt;
    fn g_file_set_contents(path: Str, data: Str, length: isize, error: *mut Obj) -> Int;
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_notification_new(title: Str) -> Obj;
    fn g_application_send_notification(app: Obj, key: Str, n: Obj);
    fn g_application_withdraw_notification(app: Obj, key: Str);
}
const WARNING_ID: &str = "notch-keep-awake-ending";
struct Controls {
    app: Obj,
    window: Obj,
    button: Obj,
    popup: Obj,
    status: Obj,
    presets: [Obj; 6],
    indefinite: Obj,
    work: Obj,
    work_time: RefCell<String>,
    dialog: Cell<Obj>,
    entry: Cell<Obj>,
    low: Obj,
    app_list: Obj,
    extend: Obj,
    stop: Obj,
    apps: RefCell<Vec<(Obj, apps::App)>>,
    chosen: RefCell<String>,
    inhibitor: RefCell<Option<Inhibitor>>,
    end: Cell<Option<u64>>,
    fd: RefCell<Option<OwnedFd>>,
    process_source: Cell<UInt>,
    timer: Cell<UInt>,
    battery_wing: Cell<bool>,
    alerts: Cell<bool>,
    power: RefCell<Option<power::Power>>,
    power_timer: Cell<UInt>,
    message: RefCell<String>,
    warned: Cell<bool>,
    warning_at: Cell<Option<u64>>,
    #[cfg(target_os = "linux")]
    alarm: Option<crate::focus::alarm::Alarm>,
}
thread_local! {static UI:Cell<*const Controls>=const{Cell::new(null())};}
unsafe fn controls() -> Option<&'static Controls> {
    UI.get().as_ref()
}
pub unsafe fn menu_open() -> bool {
    controls().is_some_and(|u| gtk_widget_get_mapped(u.popup) != FALSE || !u.dialog.get().is_null())
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn parse_clock(s: &str) -> Option<(i32, i32)> {
    let (h, m) = s.split_once(':')?;
    if h.len() > 2 || m.len() != 2 || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some((h, m))
}
fn work_end(time: u64, s: &str) -> Option<u64> {
    let (hour, minute) = parse_clock(s)?;
    let ts = time as libc::time_t;
    unsafe {
        let mut local = std::mem::MaybeUninit::<libc::tm>::uninit();
        if libc::localtime_r(&ts, local.as_mut_ptr()).is_null() {
            return None;
        }
        let mut local = local.assume_init();
        local.tm_hour = hour;
        local.tm_min = minute;
        local.tm_sec = 0;
        local.tm_isdst = -1;
        let target = libc::mktime(&mut local);
        (target > ts).then_some(target as u64)
    }
}
unsafe fn clock(w: Obj) -> String {
    std::ffi::CStr::from_ptr(gtk_entry_get_text(w))
        .to_string_lossy()
        .into_owned()
}
unsafe fn item(menu: Obj, text: &str) -> Obj {
    let w = gtk_menu_item_new_with_label(cs(text).as_ptr());
    gtk_menu_shell_append(menu, w);
    w
}
unsafe fn action(menu: Obj, text: &str) -> Obj {
    let w = item(menu, text);
    signal!(w, "activate", choose);
    w
}
pub unsafe fn make(header: Obj, app: Obj, window: Obj) -> Obj {
    let b = gtk_menu_button_new();
    if gtk_icon_theme_has_icon(gtk_icon_theme_get_default(), cs(ICON).as_ptr()) != FALSE {
        gtk_button_set_image(b, icon(ICON, SMALL_ICON));
    } else {
        gtk_button_set_label(b, cs(ICON_FALLBACK).as_ptr());
    }
    info(b, TITLE);
    pack(header, b, false);
    let popup = gtk_menu_new();
    gtk_menu_button_set_popup(b, popup);
    let status = item(popup, OFF);
    gtk_widget_set_sensitive(status, FALSE);
    let extend = action(popup, "Add 15 minutes");
    let stop = action(popup, "Turn off");
    let presets = PRESETS.map(|v| {
        action(
            popup,
            &if v < MINUTE as u32 {
                format!("{v} minutes")
            } else if v == MINUTE as u32 {
                "1 hour".into()
            } else {
                format!("{} hours", v / MINUTE as u32)
            },
        )
    });
    let indefinite = action(popup, "Until turned off");
    let work = action(popup, "Until end of workday");
    let app_row = item(popup, PROMPT);
    let app_list = gtk_menu_new();
    gtk_menu_item_set_submenu(app_row, app_list);
    let settings = item(popup, "Options");
    let options = gtk_menu_new();
    gtk_menu_item_set_submenu(settings, options);
    let set_work = item(options, "End of workday…");
    signal!(set_work, "activate", edit_work);
    for (row, key) in [
        (extend, "Add 15 minutes"),
        (stop, "Turn off"),
        (indefinite, "Until turned off"),
        (app_row, PROMPT),
        (settings, "Options"),
        (set_work, "End of workday…"),
    ] {
        language::menu(row, key);
    }
    let low = gtk_check_menu_item_new_with_label(cs("Stop at 10% battery").as_ptr());
    language::menu(low, "Stop at 10% battery");
    gtk_menu_shell_append(options, low);
    let alerts = gtk_check_menu_item_new_with_label(cs(power::SETTING).as_ptr());
    language::menu(alerts, power::SETTING);
    gtk_menu_shell_append(options, alerts);
    let alerts_on = state_file(power::FILE).ok().and_then(|path| fs::read_to_string(path).ok()).as_deref() != Some(power::OFF);
    gtk_check_menu_item_set_active(alerts, alerts_on as Int);
    let saved = state_file(FILE)
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let mut lines = saved.lines();
    let work_time = lines
        .next()
        .filter(|s| parse_clock(s).is_some())
        .unwrap_or(DEFAULT_END);
    gtk_check_menu_item_set_active(low, (lines.next() != Some("off")) as Int);
    let u = Box::leak(Box::new(Controls {
        app,
        window,
        button: b,
        popup,
        status,
        presets,
        indefinite,
        work,
        work_time: RefCell::new(work_time.into()),
        dialog: Cell::new(null_mut()),
        entry: Cell::new(null_mut()),
        low,
        app_list,
        extend,
        stop,
        apps: RefCell::new(Vec::new()),
        chosen: RefCell::default(),
        inhibitor: RefCell::new(None),
        end: Cell::new(None),
        fd: RefCell::new(None),
        process_source: Cell::new(0),
        timer: Cell::new(0),
        battery_wing: Cell::new(false),
        alerts: Cell::new(gtk_check_menu_item_get_active(alerts) == TRUE),
        power: RefCell::new(None),
        power_timer: Cell::new(0),
        message: RefCell::new(OFF.into()),
        warned: Cell::new(false),
        warning_at: Cell::new(None),
        #[cfg(target_os = "linux")]
        alarm: crate::focus::alarm::Alarm::listen(alarm),
    }));
    UI.set(u);
    signal!(popup, "show", show);
    signal!(low, "toggled", preferences);
    signal!(alerts, "toggled", power::toggle);
    u.update_power_watch();
    gtk_widget_show_all(popup);
    language_changed();
    b
}
pub(crate) unsafe fn language_changed() {
    if let Some(u) = controls() {
        for (&row, minutes) in u.presets.iter().zip(PRESETS) {
            let (amount, unit) = if minutes < MINUTE as u32 {
                (minutes, "minutes")
            } else {
                let hours = minutes / MINUTE as u32;
                (hours, if hours == 1 { "hour" } else { "hours" })
            };
            gtk_menu_item_set_label(row, cs(&format!("{amount} {}", text(unit))).as_ptr());
        }
        u.draw();
    }
}
unsafe extern "C" fn edit_work(_: Obj, _: Obj) {
    let Some(u) = controls() else { return };
    if !u.dialog.get().is_null() {
        return;
    }
    let dialog = gtk_dialog_new();
    u.dialog.set(dialog);
    gtk_window_set_transient_for(dialog, u.window);
    gtk_window_set_position(dialog, GTK_WIN_POS_CENTER_ALWAYS);
    gtk_window_set_modal(dialog, TRUE);
    gtk_window_set_title(dialog, cs(text("End of workday (HH:MM)")).as_ptr());
    let entry = gtk_entry_new();
    gtk_entry_set_width_chars(entry, CLOCK_WIDTH);
    gtk_entry_set_text(entry, cs(&u.work_time.borrow()).as_ptr());
    u.entry.set(entry);
    pack(gtk_dialog_get_content_area(dialog), entry, false);
    gtk_dialog_add_button(dialog, cs(text("Cancel")).as_ptr(), CANCEL);
    gtk_dialog_add_button(dialog, cs(text("Save")).as_ptr(), ACCEPT);
    signal!(dialog, "response", save_work);
    gtk_widget_show_all(dialog);
}
unsafe extern "C" fn save_work(dialog: Obj, response: Int, _: Obj) {
    let Some(u) = controls() else { return };
    if response == ACCEPT {
        let text = clock(u.entry.get());
        let Some((h, m)) = parse_clock(&text) else {
            gtk_window_set_title(
                dialog,
                cs(language::text("Enter a time from 00:00 to 23:59")).as_ptr(),
            );
            return;
        };
        u.work_time.replace(format!("{h:02}:{m:02}"));
        preferences(null_mut(), null_mut());
    }
    u.dialog.set(null_mut());
    u.entry.set(null_mut());
    gtk_widget_destroy(dialog);
}
unsafe extern "C" fn preferences(_: Obj, _: Obj) {
    let Some(u) = controls() else { return };
    if let Ok(path) = state_file(FILE) {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(p) = CString::new(path.as_os_str().as_bytes()) {
            let setting = if gtk_check_menu_item_get_active(u.low) == TRUE {
                "on"
            } else {
                "off"
            };
            g_file_set_contents(
                p.as_ptr(),
                cs(&format!("{}\n{setting}", u.work_time.borrow())).as_ptr(),
                -1,
                null_mut(),
            );
        }
    }
    u.check_power();
    u.draw();
}
unsafe extern "C" fn show(_: Obj, _: Obj) {
    let Some(u) = controls() else { return };
    if let Some(main) = ui() {
        cancel(&main.leave)
    }
    let children = gtk_container_get_children(u.app_list);
    let mut row = children;
    while let Some(node) = row.as_ref() {
        gtk_widget_destroy(node.data);
        row = node.next;
    }
    g_list_free(children);
    let mut rows = Vec::new();
    for app in apps::running() {
        let r = item(u.app_list, &app.name);
        signal!(r, "activate", select_application);
        rows.push((r, app));
    }
    if rows.is_empty() {
        let r = item(u.app_list, text("No running desktop apps"));
        gtk_widget_set_sensitive(r, FALSE);
    }
    *u.apps.borrow_mut() = rows;
    gtk_widget_show_all(u.app_list);
    u.tick();
}
unsafe extern "C" fn select_application(w: Obj, _: Obj) {
    let Some(u) = controls() else { return };
    let app = u
        .apps
        .borrow()
        .iter()
        .find(|(r, _)| *r == w)
        .map(|(_, a)| a.clone());
    if let Some(app) = app {
        if let Some(fd) = apps::watch(&app) {
            u.begin(None, Some((app.name, fd)))
        } else {
            u.message
                .replace("The application is no longer available".into());
            u.draw();
        }
    }
}
unsafe extern "C" fn choose(w: Obj, _: Obj) {
    let Some(u) = controls() else { return };
    if w == u.stop {
        u.stop(OFF);
        return;
    }
    if w == u.extend {
        if let Some(end) = u.end.get() {
            u.begin(Some(end.max(now()) + u64::from(PRESETS[0]) * MINUTE), None);
        }
    } else if w == u.indefinite {
        u.begin(None, None)
    } else if w == u.work {
        if let Some(end) = work_end(now(), &u.work_time.borrow()) {
            u.begin(Some(end), None)
        }
    } else if let Some(i) = u.presets.iter().position(|&b| b == w) {
        u.begin(Some(now() + u64::from(PRESETS[i]) * MINUTE), None)
    }
}
unsafe extern "C" fn exited(_: Int, _: Int, _: Obj) -> Int {
    if let Some(u) = controls() {
        u.process_source.set(0);
        let name = u.chosen.borrow().clone();
        u.stop(&format!("{name} quit"))
    }
    FALSE
}
#[cfg(target_os = "linux")]
unsafe extern "C" fn alarm(_: Int, _: Int, _: Obj) -> Int {
    if let Some(u) = controls() {
        if u.alarm.as_ref().is_some_and(|a| a.fired()) {
            u.tick();
        }
    }
    TRUE
}
unsafe extern "C" fn timeout(_: Obj) -> Int {
    if let Some(u) = controls() {
        u.timer.set(0);
        u.tick();
    }
    FALSE
}
pub(crate) unsafe fn watch_battery(enabled: bool) {
    if let Some(u) = controls() {
        u.battery_wing.set(enabled);
        u.update_power_watch();
        u.refresh_battery();
    }
}
impl Controls {
    unsafe fn update_power_watch(&self) {
        let needed = self.alerts.get() || self.battery_wing.get() || self.inhibitor.borrow().is_some();
        if needed && self.power.borrow().is_none() {
            self.power.replace(Some(power::Power::new()));
        } else if !needed {
            cancel(&self.power_timer);
            self.power.replace(None);
        }
    }
    unsafe fn refresh_battery(&self) {
        if self.battery_wing.get() {
            crate::media::wings::battery(self.power.borrow().as_ref().and_then(|p| p.level()));
        }
    }
    unsafe fn begin(&self, end: Option<u64>, app: Option<(String, OwnedFd)>) {
        if self.inhibitor.borrow().is_none() {
            let Some(token) = Inhibitor::acquire(self.app, self.window) else {
                self.message
                    .replace("Desktop inhibition unavailable".into());
                self.draw();
                return;
            };
            self.inhibitor.replace(Some(token));
            self.update_power_watch();
        }
        cancel(&self.process_source);
        self.fd.replace(None);
        self.chosen.borrow_mut().clear();
        if let Some((name, fd)) = app {
            let source = g_unix_fd_add(fd.as_raw_fd(), IO_READABLE, exited, null_mut());
            if source == 0 {
                self.stop("Unable to watch this application");
                return;
            }
            self.process_source.set(source);
            self.fd.replace(Some(fd));
            self.chosen.replace(name);
        }
        self.end.set(end);
        self.clear_warning();
        self.warning_at.set(
            end.and_then(|t| t.checked_sub(WARN_SECONDS))
                .filter(|t| *t > now() + 1),
        );
        if !self.check_power() {
            self.tick();
        }
    }
    unsafe fn clear_warning(&self) {
        self.warning_at.set(None);
        if self.warned.replace(false) {
            g_application_withdraw_notification(self.app, cs(WARNING_ID).as_ptr());
        }
    }
    unsafe fn check_power(&self) -> bool {
        if self.inhibitor.borrow().is_none() {
            return false;
        }
        let reason = self
            .power
            .borrow()
            .as_ref()
            .and_then(|p| p.stop_reason(gtk_check_menu_item_get_active(self.low) == TRUE));
        if let Some(reason) = reason {
            self.stop(reason);
            true
        } else {
            false
        }
    }
    unsafe fn release(&self) {
        self.inhibitor.replace(None);
        self.update_power_watch();
        self.end.set(None);
        cancel(&self.process_source);
        self.fd.replace(None);
        self.chosen.borrow_mut().clear();
        self.clear_warning();
        self.schedule(None);
    }
    unsafe fn stop(&self, reason: &str) {
        self.release();
        self.message.replace(reason.into());
        self.draw();
    }
    unsafe fn tick(&self) {
        let now = now();
        let next = self.end.get().map(|end| {
            let left = end.saturating_sub(now);
            if left == 0 {
                return now;
            }
            if self.warning_at.get().is_some_and(|t| t <= now) {
                self.warning_at.set(None);
                self.warned.set(true);
                let n = g_notification_new(cs(text("Keep awake ends soon")).as_ptr());
                g_application_send_notification(self.app, cs(WARNING_ID).as_ptr(), n);
                g_object_unref(n);
            }
            let next = self.warning_at.get().unwrap_or(end);
            if gtk_widget_get_mapped(self.popup) != FALSE {
                next.min(now + (left - 1) % MINUTE + 1)
            } else {
                next
            }
        });
        if next == Some(now) {
            self.stop("Keep awake time is up");
            return;
        }
        self.schedule(next);
        self.draw();
    }
    unsafe fn schedule(&self, next: Option<u64>) {
        cancel(&self.timer);
        #[cfg(target_os = "linux")]
        if self.alarm.as_ref().is_some_and(|a| a.schedule(next)) {
            return;
        }
        if let Some(t) = next {
            let delay = t.saturating_sub(now()).max(1) * 1000;
            self.timer
                .set(g_timeout_add(delay as UInt, timeout, null_mut()));
        }
    }
    unsafe fn draw(&self) {
        let active = self.inhibitor.borrow().is_some();
        crate::media::wings::keep_awake(active);
        let name = self.chosen.borrow();
        let text = if !active {
            let message = self.message.borrow();
            if let Some(name) = message
                .strip_suffix(" quit")
                .filter(|_| language::vietnamese())
            {
                format!("{name} đã thoát")
            } else {
                text(&message).to_owned()
            }
        } else if let Some(end) = self.end.get() {
            let mins = end.saturating_sub(now()).div_ceil(MINUTE);
            let time = if mins >= MINUTE {
                format!("{}:{:02}", mins / MINUTE, mins % MINUTE)
            } else {
                format!("{mins} {}", text("min"))
            };
            if language::vietnamese() {
                format!("Giữ máy thức · còn {time}")
            } else {
                format!("Awake · {time} remaining")
            }
        } else if !name.is_empty() {
            if language::vietnamese() {
                format!("Giữ máy thức đến khi {name} thoát")
            } else {
                format!("Awake until {name} quits")
            }
        } else {
            text("Awake until turned off").into()
        };
        gtk_menu_item_set_label(self.status, cs(&text).as_ptr());
        info(
            self.button,
            language::text(if active { "Keep awake is on" } else { TITLE }),
        );
        gtk_widget_set_visible(self.stop, active as Int);
        gtk_widget_set_visible(self.extend, (active && self.end.get().is_some()) as Int);
        gtk_menu_item_set_label(
            self.work,
            cs(&format!(
                "{} ({})",
                language::text("Until end of workday"),
                self.work_time.borrow()
            ))
            .as_ptr(),
        );
        gtk_widget_set_sensitive(
            self.work,
            work_end(now(), &self.work_time.borrow()).is_some() as Int,
        );
        shelf_ui::class(self.button, "selected", active);
    }
}
pub unsafe extern "C" fn shutdown(_: Obj, _: Obj) {
    if let Some(u) = controls() {
        u.alerts.set(false);
        u.battery_wing.set(false);
        u.release();
    }
    UI.set(null());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn work_end_uses_the_same_local_calendar_day() {
        let now = 1_800_000_000;
        let noon = work_end(now - 86400, "23:59").unwrap();
        assert_eq!(work_end(noon, "23:59"), None);
        assert_eq!(work_end(noon - 61, "23:59"), Some(noon));
        for s in ["24:00", "-1:00", "18:60", "18:0", "all day"] {
            assert_eq!(parse_clock(s), None);
        }
    }
}
