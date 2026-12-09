mod command;
#[path = "../../shared/push.rs"]
mod request;
pub(super) use command::{register, run, send};

use crate::{gtk::*, ui, Ui};
pub(super) use request::Card;
use request::Request;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ptr::{null, null_mut},
};

const CARD_WIDTH: Int = 420;
const CARD_HEIGHT: Int = 62;
const PROGRESS_HEIGHT: Int = 70;
const ROW_GAP: Int = 8;
const ICON_SIZE: Int = 32;
const TONES: [&str; 4] = ["blue", "red", "yellow", "green"];
const COMPLETE: f64 = 100.;

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_image_set_from_icon_name(image: Obj, name: Str, size: Int);
    fn gtk_progress_bar_new() -> Obj;
    fn gtk_progress_bar_set_fraction(bar: Obj, fraction: f64);
    fn gtk_icon_theme_get_default() -> Obj;
    fn gtk_icon_theme_has_icon(theme: Obj, name: Str) -> Int;
}

const SETTING: &str = "push-alerts";
const OFF: &str = "off";
const ON: &str = "on";
pub const SETTING_LABEL: &str = "Show script notifications";
pub fn enabled() -> bool {
    crate::shelf::state_file(SETTING)
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map_or(true, |value| value.trim() != OFF)
}
pub unsafe fn set_enabled(on: bool) -> bool {
    if !crate::opening::save_choice(SETTING, if on { ON } else { OFF }) {
        return false;
    }
    if !on {
        if let Some(u) = ui() {
            let mut cards = u.push.cards.borrow_mut();
            let visible = cards.front().is_some_and(|entry| entry.origin == Origin::Script);
            cards.retain(|entry| entry.origin != Origin::Script);
            drop(cards);
            if visible { u.push.refresh(); }
        }
    }
    true
}
#[derive(Clone, Copy, PartialEq)]
enum Origin { Script, Activity, Network, Usage, Device }
struct Entry { origin: Origin, card: Card }
impl std::ops::Deref for Entry {
    type Target = Card;
    fn deref(&self) -> &Card { &self.card }
}
pub(super) struct Panel {
    pub widget: Obj,
    icon: Obj,
    title: Obj,
    body: Obj,
    percent: Obj,
    progress: Obj,
    cards: RefCell<VecDeque<Entry>>,
    timer: Cell<UInt>,
    hover: Cell<bool>,
}
impl Panel {
    pub unsafe fn new(root: Obj) -> Self {
        let widget = gtk_button_new();
        crate::name(widget, "push-card");
        let row = gtk_box_new(HORIZONTAL, ROW_GAP);
        let column = gtk_box_new(VERTICAL, 0);
        let heading = gtk_box_new(HORIZONTAL, ROW_GAP);
        let icon = gtk_image_new_from_icon_name(null(), GTK_ICON_BUTTON);
        gtk_image_set_pixel_size(icon, ICON_SIZE);
        let title = gtk_label_new(null());
        crate::name(title, "push-title");
        let body = gtk_label_new(null());
        crate::name(body, "push-body");
        for label in [title, body] {
            gtk_label_set_xalign(label, 0.);
            gtk_label_set_ellipsize(label, ELLIPSIZE_END);
        }
        let percent = gtk_label_new(null());
        let progress = gtk_progress_bar_new();
        crate::pack(heading, title, true);
        crate::pack(heading, percent, false);
        crate::pack(column, heading, false);
        crate::pack(column, body, false);
        crate::pack(column, progress, false);
        crate::pack(row, icon, false);
        crate::pack(row, column, true);
        gtk_container_add(widget, row);
        crate::pack(root, widget, true);
        signal!(widget, "clicked", clicked);
        signal!(widget, "enter-notify-event", enter);
        signal!(widget, "leave-notify-event", leave);
        Self {
            widget,
            icon,
            title,
            body,
            percent,
            progress,
            cards: RefCell::default(),
            timer: Cell::default(),
            hover: Cell::default(),
        }
    }
    pub fn size(&self) -> Option<(Int, Int)> {
        self.cards.borrow().front().map(|c| {
            (
                CARD_WIDTH,
                if c.progress.is_some() {
                    PROGRESS_HEIGHT
                } else {
                    CARD_HEIGHT
                },
            )
        })
    }
    pub(super) unsafe fn clear_activities(&self, id: Option<&str>) {
        let matches = |card: &Entry| {
            card.origin == Origin::Activity && card.id.as_deref().and_then(|key| key.strip_prefix(crate::live::ALERT_PREFIX))
                .is_some_and(|key| id.map_or(true, |id| id == key))
        };
        let mut cards = self.cards.borrow_mut();
        let visible = cards.front().is_some_and(matches);
        cards.retain(|card| !matches(card));
        drop(cards);
        if visible { self.refresh(); }
    }
    pub(super) unsafe fn activity(&self, args: &[String]) {
        if let Ok(request) = request::parse(args) {
            self.enqueue(Origin::Activity, request);
        }
    }
    unsafe fn receive(&self, request: Request) {
        if !enabled() {
            return;
        }
        self.enqueue(Origin::Script, request);
    }
    pub(super) unsafe fn network(&self, card: Option<Card>) {
        let request = card.map_or_else(|| Request::Clear(crate::network::KEY.into()), Request::Show);
        self.enqueue(Origin::Network, request);
    }
    pub(super) unsafe fn device(&self, card:Card) {
        self.enqueue(Origin::Device,Request::Show(card));
    }
    pub(super) unsafe fn usage(&self) {
        self.enqueue(Origin::Usage, Request::Show(crate::usage::reset_card()));
    }
    unsafe fn enqueue(&self, origin: Origin, request: Request) {
        let mut cards = self.cards.borrow_mut();
        let changed = match request {
            Request::Clear(id) => {
                let current = cards.front().is_some_and(|c| c.origin == origin && c.id.as_ref() == Some(&id));
                cards.retain(|c| c.origin != origin || c.id.as_ref() != Some(&id));
                current
            }
            Request::Show(card) => {
                let current = card.id.is_some() && cards.front().is_some_and(|c| c.origin == origin && c.id == card.id);
                if card.id.is_some() {
                    cards.retain(|c| c.origin != origin || c.id != card.id);
                }
                let index = if current {
                    0
                } else if card.urgent {
                    cards.iter().position(|c| !c.urgent).unwrap_or(cards.len())
                } else {
                    cards.len()
                };
                cards.insert(index, Entry {origin, card});
                index == 0
            }
        };
        drop(cards);
        if changed {
            self.refresh();
        }
    }
    unsafe fn refresh(&self) {
        crate::cancel(&self.timer);
        let Some(u) = ui() else { return };
        self.visibility(u);
        if u.expanded.get() || u.cleaner.showing() || u.welcome.showing() {
            return;
        }
        u.opening.stop();
        crate::cancel(&u.animation);
        let cards = self.cards.borrow();
        if let Some(card) = cards.front() {
            gtk_label_set_text(self.title, cs(&card.title).as_ptr());
            gtk_label_set_text(self.body, cs(&card.body).as_ptr());
            gtk_widget_set_visible(self.body, (!card.body.is_empty()) as Int);
            let icon = card
                .icon
                .as_deref()
                .filter(|i| {
                    gtk_icon_theme_has_icon(gtk_icon_theme_get_default(), cs(i).as_ptr()) != FALSE
                })
                .unwrap_or(match card.progress {
                    Some(n) if n == COMPLETE => "emblem-ok-symbolic",
                    Some(_) => "view-refresh-symbolic",
                    None => "preferences-system-notifications-symbolic",
                });
            gtk_image_set_from_icon_name(self.icon, cs(icon).as_ptr(), GTK_ICON_BUTTON);
            for tone in TONES {
                crate::shelf_ui::class(self.widget, tone, tone == card.tone);
            }
            for w in [self.percent, self.progress] {
                gtk_widget_set_visible(w, card.progress.is_some() as Int);
            }
            if let Some(n) = card.progress {
                gtk_label_set_text(self.percent, cs(&format!("{n:.0}%")).as_ptr());
                gtk_progress_bar_set_fraction(self.progress, n / COMPLETE);
            }
            let ms = card.duration.as_millis().max(1) as UInt;
            self.timer.set(g_timeout_add(ms, expire, null_mut()));
        }
        crate::size(u, crate::closed_size(u.window));
    }
    pub unsafe fn visibility(&self, u: &Ui) {
        let collapsed = !u.expanded.get() && !u.cleaner.showing() && !u.welcome.showing();
        let has = self.size().is_some();
        gtk_widget_set_visible(self.widget, (collapsed && has) as Int);
        gtk_widget_set_visible(u.closed, (collapsed && !has) as Int);
    }
    pub unsafe fn resume(&self) {
        if self.size().is_some() {
            self.refresh();
        }
    }
}
unsafe extern "C" fn clicked(_: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    let card = u.push.cards.borrow_mut().pop_front();
    if let Some(entry) = card {
        if entry.origin == Origin::Usage {
            crate::usage::show(null_mut(),null_mut());
        } else if entry.origin == Origin::Network && entry.card.urgent {
            crate::network::open_settings();
        } else if let Some(url) = entry.card.open {
            g_app_info_launch_default_for_uri(cs(&url).as_ptr(), null_mut(), null_mut());
        }
    }
    u.push.refresh();
}
unsafe extern "C" fn expire(_: Obj) -> Int {
    let Some(u) = ui() else { return FALSE };
    if u.cleaner.showing() || u.welcome.showing() || u.expanded.get() || u.push.hover.get() {
        return TRUE;
    }
    u.push.timer.set(0);
    u.push.cards.borrow_mut().pop_front();
    u.push.refresh();
    FALSE
}
unsafe extern "C" fn enter(_: Obj, _: Obj, _: Obj) -> Int {
    if let Some(u) = ui() {
        u.push.hover.set(true);
    }
    FALSE
}
unsafe extern "C" fn leave(_: Obj, _: Obj, _: Obj) -> Int {
    if let Some(u) = ui() {
        u.push.hover.set(false);
    }
    FALSE
}
