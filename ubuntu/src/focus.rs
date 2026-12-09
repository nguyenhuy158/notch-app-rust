#[cfg(target_os = "linux")]
pub(crate) mod alarm;
mod state;
use crate::language::{self, text};
use crate::{button, cancel, gtk::*, icon, info, name, pack, shelf_ui, ui};
use state::{Action, Phase, Session};
use std::{
    cell::Cell,
    path::PathBuf,
    ptr::{null, null_mut},
};
const TIMER_ICON: &str = "alarm-symbolic";
const BREAK_ICON: &str = "weather-clear-symbolic";
const PAUSED_ICON: &str = "media-playback-pause-symbolic";
const UPDATE_MS: u32 = 1_000;
const COMPLETE_SECONDS: u64 = 6;
const GTK_POS_BOTTOM: Int = 3;
const UNCONSTRAINED: Int = 0;
const SMALL_ICON: Int = 16;
struct Focus {
    button: Obj,
    popup: Obj,
    status: Obj,
    presets: Obj,
    active: Obj,
    toggle: Obj,
    handle: Obj,
    title: Obj,
    closed: Obj,
    preset_buttons: [Obj; 3],
    rest: Obj,
    end: Obj,
    session: Cell<Option<Session>>,
    file: Option<PathBuf>,
    timer: Cell<UInt>,
    #[cfg(target_os = "linux")]
    alarm: Option<alarm::Alarm>,
    alert: Cell<Option<(Phase, u64)>>,
    last_icon: Cell<&'static str>,
    writing_failed: Cell<bool>,
    menu_open: Cell<bool>,
}
thread_local! {static FOCUS:Cell<*const Focus>=const{Cell::new(null())};}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_popover_new(relative: Obj) -> Obj;
    fn gtk_popover_set_relative_to(p: Obj, widget: Obj);
    fn gtk_widget_get_toplevel(w: Obj) -> Obj;
    fn gtk_popover_set_position(p: Obj, position: Int);
    fn gtk_popover_set_constrain_to(p: Obj, constrain: Int);
    fn gtk_popover_popup(p: Obj);
    fn gtk_popover_popdown(p: Obj);
    fn gtk_button_new_with_label(text: Str) -> Obj;
    fn gtk_button_set_label(w: Obj, s: Str);
    fn gtk_widget_get_pointer(w: Obj, x: *mut Int, y: *mut Int);
}
unsafe fn focus() -> Option<&'static Focus> {
    FOCUS.get().as_ref()
}
pub fn menu_open() -> bool {
    unsafe { focus().is_some_and(|f| f.menu_open.get()) }
}
fn duration(seconds: u64) -> String {
    format!("{}:{:02}", seconds / state::MINUTE, seconds % state::MINUTE)
}
unsafe fn label(w: Obj, text: &str) {
    gtk_label_set_text(w, cs(text).as_ptr())
}
unsafe fn row_button(row: Obj, title: &str) -> Obj {
    let w = gtk_button_new_with_label(cs(title).as_ptr());
    pack(row, w, true);
    signal!(w, "clicked", act);
    w
}
pub unsafe fn make(header: Obj, handle: Obj, title: Obj, closed: Obj) -> Obj {
    let b = button(TIMER_ICON, "Focus timer");
    pack(header, b, false);
    let popup = gtk_popover_new(b);
    gtk_popover_set_position(popup, GTK_POS_BOTTOM);
    gtk_popover_set_constrain_to(popup, UNCONSTRAINED);
    name(popup, "focus-popup");
    let content = gtk_box_new(VERTICAL, 6);
    name(content, "focus-menu");
    let status = gtk_label_new(null());
    gtk_label_set_xalign(status, 0.);
    name(status, "focus-status");
    pack(content, status, false);
    let presets = gtk_box_new(VERTICAL, 6);
    let times = gtk_box_new(HORIZONTAL, 4);
    let preset_buttons = state::PRESETS.map(|m| row_button(times, &format!("{m} min")));
    pack(presets, times, false);
    let rest = row_button(presets, "Take a 5-minute break");
    pack(content, presets, false);
    let active = gtk_box_new(HORIZONTAL, 4);
    let toggle = row_button(active, "Pause");
    let end = row_button(active, "Cancel session");
    pack(content, active, false);
    gtk_container_add(popup, content);
    let file = state::path().ok();
    let session = file
        .as_ref()
        .and_then(|path| state::load(path).ok())
        .flatten();
    let f = Box::leak(Box::new(Focus {
        button: b,
        popup,
        status,
        presets,
        active,
        toggle,
        handle,
        title,
        closed,
        preset_buttons,
        rest,
        end,
        session: Cell::new(session),
        file,
        timer: Cell::new(0),
        #[cfg(target_os = "linux")]
        alarm: alarm::Alarm::new(),
        alert: Cell::new(None),
        last_icon: Cell::new(TIMER_ICON),
        writing_failed: Cell::new(false),
        menu_open: Cell::new(false),
    }));
    FOCUS.set(f);
    signal!(b, "clicked", show);
    signal!(popup, "closed", dismissed);
    gtk_widget_show_all(content);
    f.refresh();
    b
}
pub(crate) unsafe fn language_changed() {
    if let Some(f) = focus() {
        for (&button, minutes) in f.preset_buttons.iter().zip(state::PRESETS) {
            gtk_button_set_label(button, cs(&format!("{minutes} {}", text("min"))).as_ptr());
        }
        gtk_button_set_label(f.rest, cs(text("Take a 5-minute break")).as_ptr());
        gtk_button_set_label(f.end, cs(text("Cancel session")).as_ptr());
        f.refresh();
    }
}
unsafe extern "C" fn show(_: Obj, _: Obj) {
    if let Some(f) = focus() {
        if let Some(u) = ui() {
            cancel(&u.leave);
            let anchor = if gtk_widget_get_toplevel(f.button) == u.window {
                f.button
            } else {
                u.header
            };
            gtk_popover_set_relative_to(f.popup, anchor);
        }
        f.menu_open.set(true);
        f.refresh();
        gtk_popover_popup(f.popup);
    }
}
unsafe extern "C" fn dismissed(_: Obj, _: Obj) {
    if let Some(f) = focus() {
        f.menu_open.set(false);
        f.refresh();
    }
    if let Some(u) = ui() {
        let (mut x, mut y) = (0, 0);
        gtk_widget_get_pointer(u.window, &mut x, &mut y);
        if x < 0
            || y < 0
            || x >= gtk_widget_get_allocated_width(u.window)
            || y >= gtk_widget_get_allocated_height(u.window)
        {
            crate::left(null_mut(), null_mut());
        }
    }
}
unsafe extern "C" fn act(w: Obj, _: Obj) {
    let Some(f) = focus() else { return };
    let action = if w == f.end {
        Action::Cancel
    } else if w == f.toggle {
        Action::Toggle
    } else if w == f.rest {
        Action::Start(Phase::Break, state::BREAK)
    } else if let Some(i) = f.preset_buttons.iter().position(|&b| b == w) {
        Action::Start(Phase::Focus, state::PRESETS[i])
    } else {
        return;
    };
    f.refresh();
    let updated = state::change(f.session.get(), action, state::now());
    if f.persist(updated) {
        f.alert.set(None);
        f.refresh();
        gtk_popover_popdown(f.popup);
    } else {
        f.refresh()
    }
}
unsafe extern "C" fn tick(_: Obj) -> Int {
    if let Some(f) = focus() {
        f.timer.set(0);
        f.refresh();
    }
    FALSE
}
impl Focus {
    fn persist(&self, session: Option<Session>) -> bool {
        let saved = self
            .file
            .as_deref()
            .is_some_and(|path| state::save(path, session).is_ok());
        self.writing_failed.set(!saved);
        if saved {
            self.session.set(session)
        }
        saved
    }
    unsafe fn refresh(&self) {
        let now = state::now();
        if let Some(s @ Session::Running(phase, _)) = self.session.get() {
            if s.remaining(now) == 0 && self.persist(None) {
                self.alert.set(Some((phase, now + COMPLETE_SECONDS)));
            }
        }
        let s = self.session.get();
        if self.alert.get().is_some_and(|(_, end)| end <= now) {
            self.alert.set(None)
        }
        let (wing, status, symbol) = match s {
            Some(session) => {
                let left = session.remaining(now);
                let minutes = left.div_ceil(state::MINUTE);
                let (mark, symbol) = match session {
                    Session::Paused(..) => ("Ⅱ", PAUSED_ICON),
                    Session::Running(Phase::Focus, _) => ("◷", TIMER_ICON),
                    Session::Running(Phase::Break, _) => ("☕", BREAK_ICON),
                };
                let phase = text(session.phase().title());
                let remaining = duration(left);
                let status = match (language::vietnamese(), session.paused()) {
                    (true, true) => format!("{phase} tạm dừng ({remaining})"),
                    (true, false) => format!("{phase} (còn {remaining})"),
                    (false, true) => format!("{phase} paused ({remaining})"),
                    (false, false) => format!("{phase} ({remaining} left)"),
                };
                let unit = if language::vietnamese() { "p" } else { "m" };
                (format!("{mark} {minutes}{unit}"), status, symbol)
            }
            None => (String::new(), text("Focus").into(), TIMER_ICON),
        };
        let completed = self.alert.get().map(|(p, _)| text(p.completed()));
        label(self.handle, completed.unwrap_or_default());
        crate::media::wings::focus(s.map(|_| wing.as_str()), completed.is_some());
        label(self.title, completed.unwrap_or_default());
        let status = if self.writing_failed.get() {
            text("Could not save Focus timer")
        } else {
            &status
        };
        label(self.status, status);
        info(
            self.button,
            if s.is_some() {
                status
            } else {
                text("Focus timer")
            },
        );
        info(
            self.closed,
            completed.unwrap_or(if s.is_some() {
                status
            } else {
                text("Expand Notch")
            }),
        );
        if self.last_icon.replace(symbol) != symbol {
            gtk_button_set_image(self.button, icon(symbol, SMALL_ICON))
        }
        gtk_widget_set_visible(self.presets, s.is_none() as Int);
        gtk_widget_set_visible(self.active, s.is_some() as Int);
        gtk_button_set_label(
            self.toggle,
            cs(text(if s.is_some_and(Session::paused) {
                "Resume"
            } else {
                "Pause"
            }))
            .as_ptr(),
        );
        shelf_ui::class(
            self.button,
            "focus-running",
            matches!(s, Some(Session::Running(Phase::Focus, _))),
        );
        shelf_ui::class(
            self.button,
            "break-running",
            matches!(s, Some(Session::Running(Phase::Break, _))),
        );
        let next = match s {
            Some(Session::Running(_, end)) => {
                let left = end.saturating_sub(now);
                let step = if self.menu_open.get() || left == 0 {
                    1
                } else {
                    (left - 1) % state::MINUTE + 1
                };
                Some(now + step)
            }
            _ => self.alert.get().map(|(_, end)| end),
        };
        #[cfg(not(target_os = "linux"))]
        let armed = false;
        #[cfg(target_os = "linux")]
        let armed = self
            .alarm
            .as_ref()
            .is_some_and(|alarm| alarm.schedule(next));
        if armed || next.is_none() {
            cancel(&self.timer)
        } else if self.timer.get() == 0 {
            self.timer.set(g_timeout_add(UPDATE_MS, tick, null_mut()));
        }
    }
}
