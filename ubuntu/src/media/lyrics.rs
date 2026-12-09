pub(crate) mod fullscreen;
mod karaoke;
mod platform;
#[path = "../../../shared/lyrics.rs"]
mod source;
use super::{
    bus::{Command, Track},
    player, Player, Work, MICRO,
};
use crate::{gtk::*, language, name, pack};
use source::{Line, Song};
use std::{
    cell::{Cell, RefCell},
    ptr::null_mut,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};

const LOOKUP_KEY: &str = "notch/lyrics-online";
const DISABLED: &str = "off";
const ENABLED: &str = "on";
const ICON: &str = "view-list-symbolic";
const LOADING: &str = "Looking up lyrics…";
const EMPTY: &str = "No lyrics available";
const CURRENT: &str = "current-lyric";
const ROW: &str = "lyric-line";
static VERSION: AtomicU64 = AtomicU64::new(0);

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_label_set_line_wrap(w: Obj, on: Int);
    fn gtk_scrolled_window_get_vadjustment(w: Obj) -> Obj;
    fn gtk_adjustment_clamp_page(a: Obj, lower: f64, upper: f64);
    fn gtk_widget_translate_coordinates(
        from: Obj,
        to: Obj,
        x: Int,
        y: Int,
        out_x: *mut Int,
        out_y: *mut Int,
    ) -> Int;
}

pub(super) struct Panel {
    karaoke: karaoke::Karaoke,
    button: Obj,
    pane: Obj,
    expand: Obj,
    pub(super) reader: Cell<Option<fullscreen::Reader>>,
    title: Obj,
    status: Obj,
    scroll: Obj,
    list: Obj,
    pub selected: Cell<bool>,
    song: RefCell<Option<Song>>,
    rows: RefCell<Vec<(Obj, Option<f64>)>>,
    current: Cell<Option<usize>>,
    worker: mpsc::Sender<(u64, Song, bool)>,
}
pub(crate) fn online() -> bool {
    crate::shelf::state_file(LOOKUP_KEY)
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map_or(true, |value| value.trim() != DISABLED)
}
pub(crate) unsafe fn set_online(on: bool) -> bool {
    if !crate::opening::save_choice(LOOKUP_KEY, if on { ENABLED } else { DISABLED }) {
        return false;
    }
    if let Some(p) = player() {
        p.lyrics.song.borrow_mut().take();
        p.lyrics.refresh(p);
    }
    true
}

impl Panel {
    pub unsafe fn new(header: Obj, root: Obj) -> Self {
        let button = super::button(ICON, "Lyrics");
        signal!(button, "clicked", toggle);
        pack(header, button, false);
        let pane = gtk_box_new(VERTICAL, 0);
        name(pane, "lyrics");
        pack(root, pane, true);
        let title = super::label("", "track-title");
        let top = gtk_box_new(HORIZONTAL, 0);
        pack(pane, top, false);
        pack(top, title, true);
        let expand = super::button("view-fullscreen-symbolic", "Full-screen lyrics");
        signal!(expand, "clicked", fullscreen::open);
        pack(top, expand, false);
        let status = gtk_label_new(std::ptr::null());
        pack(pane, status, true);
        let scroll = gtk_scrolled_window_new(null_mut(), null_mut());
        gtk_scrolled_window_set_policy(scroll, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
        pack(pane, scroll, true);
        let list = gtk_box_new(VERTICAL, 0);
        gtk_container_add(scroll, list);
        signal!(list, "size-allocate", allocated);
        let (worker, rx) = mpsc::channel::<(u64, Song, bool)>();
        std::thread::spawn(move || {
            for (version, song, online) in rx {
                let active = || VERSION.load(Ordering::Relaxed) == version;
                if active() {
                    let lines = source::load(&song, online, active);
                    if active() {
                        super::g_idle_add(loaded, Box::into_raw(Box::new((version, lines))).cast());
                    }
                }
            }
        });
        Self {
            karaoke: Default::default(),
            button,
            pane,
            expand,
            reader: Cell::default(),
            title,
            status,
            scroll,
            list,
            selected: Cell::new(false),
            song: RefCell::default(),
            rows: RefCell::default(),
            current: Cell::default(),
            worker,
        }
    }
    pub unsafe fn refresh(&self, p: &Player) {
        let song = p
            .state
            .borrow()
            .as_ref()
            .filter(|_| p.open.get() || self.reader.get().is_some())
            .map(song)
            .filter(Song::supported);
        gtk_widget_set_visible(self.button, (p.open.get() && song.is_some()) as Int);
        let visible = song.is_some() && self.selected.get();
        gtk_widget_set_visible(self.pane, (visible || self.reader.get().is_some()) as Int);
        let wanted = song.filter(|_| visible);
        if *self.song.borrow() == wanted {
            return;
        }
        let version = VERSION.fetch_add(1, Ordering::Relaxed) + 1;
        self.clear();
        if let Some(song) = &wanted {
            super::set(self.title, &format!("{} · {}", song.title, song.artist));
            self.message(LOADING);
            let _ = self.worker.send((version, song.clone(), online()));
        }
        if wanted.is_none() && self.reader.get().is_some() { self.message(EMPTY); }
        self.song.replace(wanted);
    }
    unsafe fn clear(&self) {
        self.karaoke.reset();
        self.current.set(None);
        for (row, _) in self.rows.borrow_mut().drain(..) {
            gtk_widget_destroy(row);
        }
        if let Some(p) = player() { self.karaoke.sync(p); }
    }
    unsafe fn message(&self, key: &'static str) {
        language::label(self.status, key);
        gtk_widget_show(self.status);
        gtk_widget_hide(self.scroll);
    }
    pub unsafe fn position(&self, pos: f64) {
        if let Some(p) = player() { self.karaoke.sync(p); }
        let rows = self.rows.borrow();
        let i = rows
            .partition_point(|(_, at)| at.is_some_and(|at| at <= pos))
            .checked_sub(1);
        let old = self.current.replace(i);
        if old == i {
            return;
        }
        if let Some(old) = old {
            name(rows[old].0, ROW);
        }
        if let Some(i) = i {
            let row = rows[i].0;
            name(row, CURRENT);
            self.reveal(row);
        }
    }
    unsafe fn reveal(&self, row: Obj) {
        let (mut x, mut y) = (0, 0);
        if gtk_widget_translate_coordinates(row, self.list, 0, 0, &mut x, &mut y) != FALSE {
            gtk_adjustment_clamp_page(
                gtk_scrolled_window_get_vadjustment(self.scroll),
                f64::from(y),
                f64::from(y + gtk_widget_get_allocated_height(row)),
            );
        }
    }
    pub fn showing(&self) -> bool {
        self.song.borrow().is_some()
    }
}
fn song(t: &Track) -> Song {
    Song {
        title: t.title.clone(),
        artist: t.artist.clone(),
        album: t.album.clone(),
        seconds: (t.length as f64 / MICRO).round().max(0.) as u64,
        source: t.source.clone(),
    }
}
unsafe extern "C" fn toggle(_: Obj, _: Obj) {
    if let Some(p) = player() {
        p.lyrics.selected.set(!p.lyrics.selected.get());
        p.lyrics.refresh(p);
        p.skin.display(p);
    }
}
unsafe extern "C" fn allocated(_: Obj, _: Obj, _: Obj) {
    if let Some(p) = player() {
        if let Some(i) = p.lyrics.current.get() {
            if let Some((row, _)) = p.lyrics.rows.borrow().get(i) {
                p.lyrics.reveal(*row);
            }
        }
    }
}
unsafe extern "C" fn loaded(ptr: Obj) -> Int {
    let (version, lines) = *Box::from_raw(ptr.cast::<(u64, Vec<Line>)>());
    let Some(p) = player() else { return FALSE };
    if VERSION.load(Ordering::Relaxed) != version {
        return FALSE;
    }
    let pane = &p.lyrics;
    if lines.is_empty() {
        pane.message(EMPTY);
        return FALSE;
    }
    let mut rows = pane.rows.borrow_mut();
    for line in lines {
        let text = gtk_label_new(cs(&line.words).as_ptr());
        gtk_label_set_xalign(text, 0.);
        gtk_label_set_line_wrap(text, TRUE);
        let row = if line.at.is_some() {
            let row = gtk_button_new();
            gtk_container_add(row, text);
            signal!(row, "clicked", seek);
            row
        } else {
            text
        };
        name(row, ROW);
        pack(pane.list, row, false);
        rows.push((row, line.at));
    }
    drop(rows);
    gtk_widget_hide(pane.status);
    gtk_widget_show_all(pane.scroll);
    super::update_position(p);
    FALSE
}
unsafe extern "C" fn seek(widget: Obj, _: Obj) {
    let Some(p) = player() else { return };
    let state = p.state.borrow();
    let Some(t) = state.as_ref().filter(|t| t.seek) else {
        return;
    };
    let rows = p.lyrics.rows.borrow();
    if let Some((_, Some(at))) = rows.iter().find(|(w, _)| *w == widget) {
        let _ = p.worker.send(Work::Send(
            t.source.clone(),
            t.track_id.clone(),
            Command::Seek(((*at * MICRO) as i64).clamp(0, t.length)),
        ));
    }
}
