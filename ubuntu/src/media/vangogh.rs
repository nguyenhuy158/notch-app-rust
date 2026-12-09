mod paint;
use super::*;
use crate::{cancel, shelf_ui::class, ALIGN_CENTER};
pub(crate) use paint::{decode, kuwahara};

pub(super) const COVER_SIZE: Int = 104;
const BADGE_SIZE: Int = 24;
const COLUMN_GAP: Int = 18;
const FRAME_MS: UInt = 140;
const BAR_HEIGHT: Int = 28;
const ALIGN_END: Int = 2;
const SYNC_CREATE: UInt = 2;
const CONTROLS: [(&str, &str); 5] = [
    ("media-playlist-shuffle-symbolic", "Shuffle"),
    ("media-skip-backward-symbolic", "Previous"),
    ("media-playback-start-symbolic", "Play"),
    ("media-skip-forward-symbolic", "Next"),
    ("media-playlist-repeat-symbolic", "Repeat"),
];
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_widget_set_halign(w: Obj, align: Int);
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_overlay_new() -> Obj;
    fn gtk_overlay_add_overlay(w: Obj, c: Obj);
    fn gtk_overlay_set_overlay_pass_through(w: Obj, c: Obj, pass: Int);
    fn gtk_range_get_adjustment(w: Obj) -> Obj;
    fn gtk_range_set_adjustment(w: Obj, a: Obj);
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_button_clicked(w: Obj);
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_bind_property(source: Obj, from: Str, dest: Obj, to: Str, flags: UInt) -> Obj;
    fn g_object_ref(w: Obj) -> Obj;
}
pub(crate) use paint::background;
use paint::{brush, equalizer};

pub(super) struct Face {
    pub root: Obj,
    pub visible: Cell<bool>,
    pub scale: Obj,
    elapsed: Obj,
    duration: Obj,
    cover: Obj,
    source: Obj,
    credit: Obj,
    artwork: Obj,
    empty: Obj,
    body: Obj,
    live: Obj,
    progress: Obj,
    meter: Obj,
    controls: [Obj; 5],
    standard: [Obj; 5],
    raw: Cell<Obj>,
    art_dirty: Cell<bool>,
    frame: Cell<UInt>,
    timer: Cell<UInt>,
    last_desktop: RefCell<Option<String>>,
}
unsafe fn bind(src: Obj, dest: Obj, prop: &str) {
    let prop = cs(prop);
    g_object_bind_property(src, prop.as_ptr(), dest, prop.as_ptr(), SYNC_CREATE);
}
unsafe extern "C" fn clicked(w: Obj, _: Obj) {
    let Some(p) = player() else { return };
    let face = &p.vangogh;
    if let Some(i) = face.controls.iter().position(|&b| b == w) {
        gtk_button_clicked(face.standard[i]);
    } else if let Some(t) = p.state.borrow().as_ref().filter(|t| t.raise) {
        let _ = p.worker.send(Work::Send(
            t.source.clone(),
            t.track_id.clone(),
            Command::Raise,
        ));
    }
}
unsafe extern "C" fn finish_drag(w: Obj, e: Obj, data: Obj) -> Int {
    if player().is_some_and(|p| p.dragging.get()) {
        end_seek(w, e, data)
    } else {
        FALSE
    }
}
pub(crate) fn active() -> bool {
    player().is_some_and(|p| p.vangogh.visible.get())
}
unsafe extern "C" fn animate(_: Obj) -> Int {
    let Some(p) = player() else { return FALSE };
    let f = &p.vangogh;
    f.frame.set(f.frame.get().wrapping_add(1));
    gtk_widget_queue_draw(f.scale);
    gtk_widget_queue_draw(f.meter);
    TRUE
}
impl Face {
    pub unsafe fn make(shared_scale: Obj, title: Obj, artist: Obj, standard: [Obj; 5]) -> Self {
        let root = gtk_box_new(VERTICAL, 0);
        name(root, "vg-player");
        let empty = gtk_label_new(null());
        language::label(empty, "Nothing playing");
        name(empty, "vg-empty");
        pack(root, empty, true);
        let body = gtk_box_new(HORIZONTAL, COLUMN_GAP);
        pack(root, body, true);
        let artwork = gtk_button_new();
        name(artwork, "vg-art");
        let cover = gtk_drawing_area_new();
        gtk_widget_set_size_request(cover, COVER_SIZE, COVER_SIZE);
        signal!(cover, "draw", paint::cover);
        gtk_container_add(artwork, cover);
        language::tooltip(artwork, "Open player");
        signal!(artwork, "clicked", clicked);
        let overlay = gtk_overlay_new();
        gtk_widget_set_valign(overlay, ALIGN_CENTER);
        gtk_container_add(overlay, artwork);
        let source = crate::icon(LOGO, BADGE_SIZE);
        name(source, "vg-source");
        gtk_widget_set_halign(source, ALIGN_END);
        gtk_widget_set_valign(source, ALIGN_END);
        gtk_overlay_add_overlay(overlay, source);
        gtk_overlay_set_overlay_pass_through(overlay, source, TRUE);
        pack(body, overlay, false);
        let column = gtk_box_new(VERTICAL, 0);
        gtk_widget_set_valign(column, ALIGN_CENTER);
        pack(body, column, true);
        let top = gtk_box_new(HORIZONTAL, 0);
        pack(column, top, false);
        let credit = gtk_button_new();
        name(credit, "vg-credits");
        let text = gtk_box_new(VERTICAL, 0);
        let headline = label("", "vg-title");
        bind(title, headline, "label");
        pack(text, headline, false);
        let byline = gtk_box_new(HORIZONTAL, 6);
        let author = label("", "vg-artist");
        bind(artist, author, "label");
        pack(byline, author, false);
        let meter = gtk_drawing_area_new();
        gtk_widget_set_size_request(meter, 16, 13);
        signal!(meter, "draw", equalizer);
        pack(byline, meter, false);
        pack(text, byline, false);
        gtk_container_add(credit, text);
        language::tooltip(credit, "Open player");
        signal!(credit, "clicked", clicked);
        pack(top, credit, true);
        let sleep = sleep::button();
        gtk_widget_set_valign(sleep, ALIGN_CENTER);
        pack(top, sleep, false);
        let progress = gtk_box_new(HORIZONTAL, 5);
        let elapsed = label("", "vg-duration");
        pack(progress, elapsed, false);
        let scale = gtk_scale_new_with_range(HORIZONTAL, 0., 1., 1.);
        gtk_range_set_adjustment(scale, gtk_range_get_adjustment(shared_scale));
        gtk_scale_set_draw_value(scale, FALSE);
        gtk_widget_set_size_request(scale, -1, BAR_HEIGHT);
        language::tooltip(scale, "Seek");
        signal!(scale, "draw", brush);
        signal!(scale, "button-press-event", start_seek);
        signal!(scale, "button-release-event", finish_drag);
        signal!(scale, "key-release-event", end_seek);
        pack(progress, scale, true);
        let duration = label("", "vg-duration");
        pack(progress, duration, false);
        pack(column, progress, false);
        let live = label("", "vg-live");
        language::label(live, "━   Live");
        pack(column, live, false);
        let row = gtk_box_new(HORIZONTAL, 7);
        gtk_widget_set_halign(row, ALIGN_CENTER);
        pack(column, row, false);
        let controls = CONTROLS.map(|(symbol, title)| {
            let b = button(symbol, title);
            gtk_widget_set_valign(b, ALIGN_CENTER);
            pack(row, b, false);
            signal!(b, "clicked", clicked);
            b
        });
        for (i, (&src, &dest)) in standard.iter().zip(&controls).enumerate() {
            bind(src, dest, "sensitive");
            bind(src, dest, "tooltip-text");
            name(
                dest,
                ["vg-mode", "vg-skip", "vg-play", "vg-skip", "vg-mode"][i],
            );
        }
        Self {
            root,
            visible: Cell::new(false),
            scale,
            cover,
            source,
            credit,
            artwork,
            empty,
            body,
            live,
            progress,
            meter,
            controls,
            standard,
            elapsed,
            duration,
            raw: Cell::new(null_mut()),
            art_dirty: Cell::new(false),
            frame: Cell::new(0),
            timer: Cell::new(0),
            last_desktop: RefCell::new(None),
        }
    }
    pub unsafe fn display(&self, on: bool, p: &Player) {
        gtk_widget_set_visible(self.root, on as Int);
        if self.visible.replace(on) != on {
            if let Some(u) = crate::ui() {
                class(u.root, "vangogh", on);
                gtk_widget_queue_draw(u.root);
            }
            if on {
                self.update(p.state.borrow().as_ref());
                self.paint_art();
            } else {
                cancel(&self.timer);
            }
        }
    }
    pub unsafe fn art(&self, square: Obj) {
        if !square.is_null() {
            g_object_ref(square);
        }
        let prev = self.raw.replace(square);
        if !prev.is_null() {
            g_object_unref(prev);
        }
        self.art_dirty.set(true);
        if self.visible.get() {
            self.paint_art();
        }
    }
    unsafe fn paint_art(&self) {
        if self.art_dirty.replace(false) {
            paint::oil(self.raw.get());
            gtk_widget_queue_draw(self.cover);
        }
    }
    pub unsafe fn position(&self, pos: i64, length: i64) {
        if self.visible.get() {
            set(self.elapsed, &clock(pos));
            set(self.duration, &clock(length));
        }
    }
    pub unsafe fn update(&self, track: Option<&Track>) {
        if !self.visible.get() {
            return;
        }
        let rest = Track::default();
        let t = track.unwrap_or(&rest);
        gtk_widget_set_visible(self.empty, track.is_none() as Int);
        gtk_widget_set_visible(self.body, track.is_some() as Int);
        gtk_widget_set_visible(self.live, (t.length <= 0) as Int);
        gtk_widget_set_visible(self.progress, (t.length > 0) as Int);
        gtk_widget_set_visible(self.meter, t.playing as Int);
        gtk_widget_set_sensitive(self.scale, t.seek as Int);
        gtk_widget_set_sensitive(self.artwork, t.raise as Int);
        gtk_widget_set_sensitive(self.credit, t.raise as Int);
        let modes = t.shuffle.zip(t.repeat).is_some() as Int;
        gtk_widget_set_visible(self.controls[0], modes);
        gtk_widget_set_visible(self.controls[4], modes);
        class(self.controls[0], "active", t.shuffle == Some(true));
        class(
            self.controls[4],
            "active",
            t.repeat.is_some_and(|m| m != Repeat::Off),
        );
        let symbol = if t.playing {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        };
        gtk_image_set_from_icon_name(
            gtk_button_get_image(self.controls[2]),
            cs(symbol).as_ptr(),
            GTK_ICON_BUTTON,
        );
        language::tooltip(self.controls[2], if t.playing { "Pause" } else { "Play" });
        let repeat = if t.repeat == Some(Repeat::One) {
            "media-playlist-repeat-song-symbolic"
        } else {
            "media-playlist-repeat-symbolic"
        };
        gtk_image_set_from_icon_name(
            gtk_button_get_image(self.controls[4]),
            cs(repeat).as_ptr(),
            GTK_ICON_BUTTON,
        );
        if self.last_desktop.borrow().as_deref() != Some(&t.desktop) {
            set_source_badge(self.source, &t.desktop, BADGE_SIZE);
            self.last_desktop.replace(Some(t.desktop.clone()));
        }
        if t.playing && self.timer.get() == 0 {
            self.timer.set(g_timeout_add(FRAME_MS, animate, null_mut()));
        } else if !t.playing {
            cancel(&self.timer);
        }
        gtk_widget_queue_draw(self.scale);
    }
}
