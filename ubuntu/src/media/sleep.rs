mod engine;
use super::{player, refresh, Track};
use crate::gtk::*;
use crate::language::{self, text};
use crate::{icon, info, shelf_ui};
use engine::{Action, Song, Status, Timer, MINUTE};
use std::{
    cell::{Cell, RefCell},
    ptr::null_mut,
    sync::mpsc::{self, Sender},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const PRESETS: [u64; 5] = [15, 30, 45, 60, 90];
const MOON: &str = "weather-clear-night-symbolic";
const CANCEL: &str = "Cancel timer";
const END: &str = "After this song";
const EXTENSION: &str = "Add 15 minutes";
const IDLE: &str = "Sleep timer";
const QUIT_WAIT: Duration = Duration::from_secs(3);
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_menu_button_new() -> Obj;
    fn gtk_menu_button_set_popup(button: Obj, menu: Obj);
    fn gtk_menu_new() -> Obj;
    fn gtk_menu_item_new_with_label(text: Str) -> Obj;
    fn gtk_menu_item_set_label(w: Obj, text: Str);
    fn gtk_menu_shell_append(menu: Obj, item: Obj);
    fn gtk_widget_set_sensitive(w: Obj, value: Int);
    fn gtk_widget_get_mapped(w: Obj) -> Int;
}
struct Menu {
    button: Obj,
    popup: Obj,
    label: Obj,
    presets: [Obj; 5],
    extend: Obj,
    cancel: Obj,
    end: Obj,
}
struct Controls {
    menus: RefCell<Vec<Menu>>,
    status: Cell<Status>,
    worker: Sender<Action>,
    fallback: Cell<UInt>,
    #[cfg(target_os = "linux")]
    alarm: Option<crate::focus::alarm::Alarm>,
}
thread_local! {static UI:Cell<*const Controls>=const{Cell::new(std::ptr::null())};}
fn ui() -> Option<&'static Controls> {
    unsafe { UI.get().as_ref() }
}
pub(crate) fn active() -> bool {
    ui().is_some_and(|u| u.status.get().active)
}
fn status_text(s: Status) -> String {
    if s.fading {
        text("Fading out…").into()
    } else if s.song {
        text(END).into()
    } else if let Some(end) = s.end {
        let seconds = end
            .duration_since(SystemTime::now())
            .unwrap_or_default()
            .as_secs();
        let minutes = seconds.div_ceil(MINUTE).max(1);
        if language::vietnamese() {
            format!("Còn {minutes} phút")
        } else {
            format!("{minutes} min remaining")
        }
    } else {
        text(IDLE).into()
    }
}
pub(crate) unsafe fn language_changed() {
    if let Some(u) = ui() {
        for menu in u.menus.borrow().iter() {
            for (&row, minutes) in menu.presets.iter().zip(PRESETS) {
                gtk_menu_item_set_label(row, cs(&format!("{minutes} {}", text("min"))).as_ptr());
            }
        }
        draw(u);
    }
}
unsafe fn draw(u: &Controls) {
    let state = u.status.get();
    let label = cs(&status_text(state));
    let has_track = player().is_some_and(|p| p.state.borrow().is_some());
    for menu in u.menus.borrow().iter() {
        gtk_menu_item_set_label(menu.label, label.as_ptr());
        info(menu.button, &status_text(state));
        shelf_ui::class(menu.button, "selected", state.active);
        gtk_widget_set_sensitive(menu.end, has_track as Int);
        gtk_widget_set_visible(menu.extend, (state.active && !state.song) as Int);
        gtk_widget_set_visible(menu.cancel, state.active as Int);
    }
}
unsafe extern "C" fn menu_toggled(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        draw(u);
    }
}
unsafe extern "C" fn picked(item: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    let menus = u.menus.borrow();
    for menu in menus.iter() {
        let action = if item == menu.extend {
            Action::Extend
        } else if item == menu.cancel {
            Action::Cancel
        } else if item == menu.end {
            let Some(song) = player().and_then(|p| p.state.borrow().as_ref().map(Song::from))
            else {
                return;
            };
            Action::End(song)
        } else if let Some(i) = menu.presets.iter().position(|&x| x == item) {
            Action::Set(PRESETS[i])
        } else {
            continue;
        };
        let _ = u.worker.send(action);
        break;
    }
}
pub(super) fn track(t: Option<&Track>) {
    if let Some(u) = ui() {
        if u.status.get().song {
            let _ = u.worker.send(Action::Track(t.map(Song::from)));
        }
    }
}
pub(crate) unsafe fn menu_open() -> bool {
    ui().is_some_and(|u| {
        u.menus
            .borrow()
            .iter()
            .any(|m| gtk_widget_get_mapped(m.popup) != FALSE)
    })
}
pub(crate) fn shutdown() {
    if let Some(u) = ui() {
        let (tx, rx) = mpsc::channel();
        if u.worker.send(Action::Quit(tx)).is_ok() {
            let _ = rx.recv_timeout(QUIT_WAIT);
        }
    }
}
#[cfg(target_os = "linux")]
unsafe extern "C" fn wake_fd(_: Int, _: Int, _: Obj) -> Int {
    if let Some(u) = ui() {
        if u.alarm.as_ref().is_some_and(|a| a.fired()) {
            let _ = u.worker.send(Action::Wake);
        }
    }
    TRUE
}
unsafe extern "C" fn wake(_: Obj) -> Int {
    if let Some(u) = ui() {
        u.fallback.set(0);
        let _ = u.worker.send(Action::Wake);
    }
    FALSE
}
unsafe fn schedule(u: &Controls, when: Option<SystemTime>) {
    crate::cancel(&u.fallback);
    #[cfg(target_os = "linux")]
    if let Some(alarm) = &u.alarm {
        if alarm.schedule_after_epoch(when.map(|t| {
            t.duration_since(UNIX_EPOCH)
                .unwrap_or(Duration::from_nanos(1))
        })) {
            return;
        }
    }
    if let Some(t) = when {
        let ms = t
            .duration_since(SystemTime::now())
            .unwrap_or_default()
            .as_millis()
            .clamp(1, UInt::MAX as u128) as UInt;
        u.fallback.set(g_timeout_add(ms, wake, null_mut()));
    }
}
unsafe extern "C" fn update(data: Obj) -> Int {
    let status = *Box::from_raw(data.cast::<Status>());
    if let Some(u) = ui() {
        let old = u.status.replace(status);
        schedule(u, status.next);
        if old.active != status.active
            || old.song != status.song
            || old.end != status.end
            || old.fading != status.fading
        {
            draw(u);
        }
        if old.active != status.active {
            if let Some(p) = player() {
                super::update_observation(p);
            }
        }
        if status.song && !old.song {
            if let Some(p) = player() {
                refresh(p);
            }
        }
    }
    FALSE
}
unsafe fn init() -> &'static Controls {
    if let Some(u) = ui() {
        return u;
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut timer = Timer::default();
        for action in rx {
            if let Some(s) = timer.apply(action, SystemTime::now()) {
                super::g_idle_add(update, Box::into_raw(Box::new(s)).cast());
            }
        }
    });
    let u = Box::leak(Box::new(Controls {
        menus: Default::default(),
        status: Cell::default(),
        worker: tx,
        fallback: Cell::new(0),
        #[cfg(target_os = "linux")]
        alarm: crate::focus::alarm::Alarm::listen(wake_fd),
    }));
    UI.set(u);
    u
}
unsafe fn item(menu: Obj, text: &str) -> Obj {
    let w = gtk_menu_item_new_with_label(cs(text).as_ptr());
    gtk_menu_shell_append(menu, w);
    signal!(w, "activate", picked);
    w
}
pub(crate) unsafe fn button() -> Obj {
    let u = init();
    let b = gtk_menu_button_new();
    info(b, IDLE);
    crate::name(b, "sleep-timer");
    gtk_button_set_image(b, icon(MOON, 14));
    let popup = gtk_menu_new();
    let label = gtk_menu_item_new_with_label(cs(IDLE).as_ptr());
    gtk_menu_shell_append(popup, label);
    gtk_widget_set_sensitive(label, FALSE);
    let extend = item(popup, EXTENSION);
    let cancel = item(popup, CANCEL);
    let presets = PRESETS.map(|m| item(popup, &format!("{m} {}", text("min"))));
    let end = item(popup, END);
    for (widget, key) in [(extend, EXTENSION), (cancel, CANCEL), (end, END)] {
        language::menu(widget, key);
    }
    gtk_widget_show_all(popup);
    gtk_menu_button_set_popup(b, popup);
    u.menus.borrow_mut().push(Menu {
        button: b,
        popup,
        label,
        presets,
        extend,
        cancel,
        end,
    });
    signal!(b, "toggled", menu_toggled);
    draw(u);
    b
}
