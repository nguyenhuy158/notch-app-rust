mod text;
#[path = "../../../../shared/karaoke.rs"]
mod timing;

use crate::{
    gtk::*,
    language,
    media::{self, player, Player},
};
use std::{
    cell::{Cell, RefCell},
    ptr::null_mut,
};

const FRAME_MS: UInt = 16;
const FRACTION_STEPS: f64 = 100.;
pub(super) const KEY: UInt = b'k' as UInt;
const ON: &str = "Highlight the words as they're sung (K)";
const OFF: &str = "Turn karaoke off (K)";
const UNAVAILABLE: &str = "This song has no synced lyrics";

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_button_new_with_label(label: Str) -> Obj;
    fn gtk_bin_get_child(button: Obj) -> Obj;
}

#[derive(Default)]
pub(super) struct Karaoke {
    enabled: Cell<bool>,
    timer: Cell<UInt>,
    label: Cell<Option<Obj>>,
    boundaries: RefCell<Vec<UInt>>,
    drawn: Cell<Option<UInt>>,
}
impl Karaoke {
    pub(super) unsafe fn button() -> Obj {
        let button = gtk_button_new_with_label(cs("Karaoke").as_ptr());
        signal!(button, "clicked", clicked);
        button
    }
    unsafe fn clear_label(&self) {
        if let Some(label) = self.label.take() {
            text::clear(label);
        }
        self.drawn.set(None);
    }
    pub(super) unsafe fn reset(&self) {
        crate::cancel(&self.timer);
        self.clear_label();
    }
    pub(super) unsafe fn sync(&self, p: &Player) {
        let Some(reader) = p.lyrics.reader.get() else {
            return;
        };
        let available = p
            .lyrics
            .rows
            .borrow()
            .first()
            .is_some_and(|(_, at)| at.is_some());
        let help = if !available {
            UNAVAILABLE
        } else if self.enabled.get() {
            OFF
        } else {
            ON
        };
        language::tooltip(reader.karaoke, help);
        media::gtk_widget_set_sensitive(reader.karaoke, available as Int);
        crate::shelf_ui::class(reader.karaoke, "singing", self.enabled.get() && available);
        crate::shelf_ui::class(p.lyrics.pane, "singing", self.enabled.get() && available);
        if self.paint(p) {
            if self.timer.get() == 0 {
                self.timer.set(g_timeout_add(FRAME_MS, tick, null_mut()));
            }
        } else {
            crate::cancel(&self.timer);
        }
    }
    unsafe fn paint(&self, p: &Player) -> bool {
        if !self.enabled.get() || p.lyrics.reader.get().is_none() {
            return false;
        }
        let state = p.state.borrow();
        let Some(track) = state.as_ref() else {
            return false;
        };
        let pos = media::estimated(p, track) as f64 / media::MICRO;
        let rows = p.lyrics.rows.borrow();
        let Some(index) = rows
            .partition_point(|(_, at)| at.is_some_and(|at| at <= pos))
            .checked_sub(1)
        else {
            self.clear_label();
            return false;
        };
        let (row, Some(start)) = rows[index] else {
            return false;
        };
        let label = gtk_bin_get_child(row);
        if self.label.get() != Some(label) {
            self.clear_label();
            self.label.set(Some(label));
            self.boundaries.replace(text::label_boundaries(label));
        }
        let ends = self.boundaries.borrow();
        let count = ends.len() - 1;
        let span = timing::duration(start, rows.get(index + 1).and_then(|(_, at)| *at), count);
        let lit = timing::frontier(pos, start, span, count);
        let key = (lit * FRACTION_STEPS).round() as UInt;
        if self.drawn.replace(Some(key)) != Some(key) {
            text::paint(label, &ends, lit);
        }
        track.playing && count > 0 && pos < start + span
    }
}
pub(super) unsafe fn toggle() {
    let Some(p) = player() else { return };
    if !p
        .lyrics
        .rows
        .borrow()
        .first()
        .is_some_and(|(_, at)| at.is_some())
    {
        return;
    }
    let k = &p.lyrics.karaoke;
    k.reset();
    k.enabled.set(!k.enabled.get());
    k.sync(p);
}
unsafe extern "C" fn clicked(_: Obj, _: Obj) {
    toggle();
}
unsafe extern "C" fn tick(_: Obj) -> Int {
    let Some(p) = player() else { return FALSE };
    if p.lyrics.karaoke.paint(p) {
        TRUE
    } else {
        p.lyrics.karaoke.timer.set(0);
        FALSE
    }
}
