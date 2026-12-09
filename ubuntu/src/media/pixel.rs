use self::bus::Repeat;
use super::*;
use crate::{cancel, shelf_ui::class};
const SEGMENTS: Int = 20;
const GAP: f64 = 2.;
const HEIGHT: f64 = 6.;
const BANNER_MS: u32 = 1200;
const BEAT_MS: u32 = 230;
pub(super) const COVER_SIZE: Int = 94;
const ALIGN_CENTER: Int = 3;
const COMPLETE: f64 = 0.9;
const LEVEL_UP: &str = "LEVEL UP!";
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_widget_set_margin_start(w: Obj, pixels: Int);
    fn gtk_widget_set_margin_end(w: Obj, pixels: Int);
    fn gtk_widget_set_margin_bottom(w: Obj, pixels: Int);
    fn gtk_widget_set_halign(w: Obj, align: Int);
    fn gtk_widget_set_valign(w: Obj, align: Int);
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_overlay_new() -> Obj;
    fn gtk_overlay_add_overlay(w: Obj, c: Obj);
    fn gtk_overlay_set_overlay_pass_through(w: Obj, c: Obj, on: Int);
    fn gtk_range_get_adjustment(w: Obj) -> Obj;
    fn gtk_range_set_adjustment(w: Obj, a: Obj);
    fn gtk_adjustment_get_upper(a: Obj) -> f64;
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_revealer_new() -> Obj;
    fn gtk_revealer_set_transition_type(w: Obj, t: Int);
    fn gtk_revealer_set_transition_duration(w: Obj, d: UInt);
    fn gtk_revealer_set_reveal_child(w: Obj, on: Int);
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_set_source_rgba(c: Obj, r: f64, g: f64, b: f64, a: f64);
    fn cairo_rectangle(c: Obj, x: f64, y: f64, w: f64, h: f64);
    fn cairo_fill(c: Obj);
}
pub(super) struct Face {
    pub root: Obj,
    pub cover: Obj,
    body: Obj,
    empty: Obj,
    cover_button: Obj,
    source_icon: Obj,
    last_desktop: RefCell<Option<String>>,
    title: Obj,
    artist: Obj,
    level: Obj,
    time: Obj,
    progress_row: Obj,
    live: Obj,
    scale: Obj,
    meter: Obj,
    controls: [Obj; 3],
    shuffle: Obj,
    repeat: Obj,
    banner: Obj,
    banner_level: Obj,
    pub selected: Cell<bool>,
    score: Cell<u64>,
    beat: Cell<u32>,
    frame: Cell<u32>,
    banner_timer: Cell<u32>,
}
unsafe fn control(row: Obj, symbol: &str, title: &'static str) -> Obj {
    let w = button(symbol, title);
    pack(row, w, false);
    signal!(w, "clicked", action);
    w
}
unsafe extern "C" fn action(w: Obj, _: Obj) {
    let Some(p) = player() else { return };
    let f = &p.pixel;
    let state = p.state.borrow();
    let Some(t) = state.as_ref() else { return };
    let cmd = if w == f.controls[0] {
        Command::Previous
    } else if w == f.controls[1] {
        Command::Toggle
    } else if w == f.controls[2] {
        Command::Next
    } else if w == f.cover_button && t.raise {
        Command::Raise
    } else if let Some((shuffle, repeat)) = t.shuffle.zip(t.repeat) {
        if w == f.shuffle {
            Command::Shuffle(!shuffle)
        } else if w == f.repeat {
            Command::Loop(repeat.next())
        } else {
            return;
        }
    } else {
        return;
    };
    let _ = p
        .worker
        .send(Work::Send(t.source.clone(), t.track_id.clone(), cmd));
}
unsafe extern "C" fn segments(w: Obj, cr: Obj, _: Obj) -> Int {
    let width = f64::from(gtk_widget_get_allocated_width(w));
    let height = f64::from(gtk_widget_get_allocated_height(w));
    let total = gtk_adjustment_get_upper(gtk_range_get_adjustment(w));
    let progress = gtk_range_get_value(w) / total.max(1.);
    let segment = (width + GAP) / f64::from(SEGMENTS);
    for i in 0..SEGMENTS {
        let lit = f64::from(i) / f64::from(SEGMENTS) < progress;
        if lit {
            cairo_set_source_rgba(cr, 0.45, 0.93, 0.45, 1.)
        } else {
            cairo_set_source_rgba(cr, 1., 1., 1., 0.18)
        }
        cairo_rectangle(
            cr,
            (segment * f64::from(i)).round(),
            ((height - HEIGHT) / 2.).round(),
            (segment - GAP).max(1.).floor(),
            HEIGHT,
        );
        cairo_fill(cr);
    }
    TRUE
}
unsafe extern "C" fn equalizer(w: Obj, cr: Obj, _: Obj) -> Int {
    let Some(p) = player() else { return FALSE };
    let beat = p.pixel.frame.get() as usize;
    let levels = [4., 10., 7., 14.];
    cairo_set_source_rgba(cr, 0.45, 0.93, 0.45, 0.90);
    let baseline = f64::from(gtk_widget_get_allocated_height(w)) / 2. + 7.;
    for col in 0..levels.len() {
        let h = levels[(col + beat) % levels.len()];
        cairo_rectangle(cr, col as f64 * 4., baseline - h, 3., h);
        cairo_fill(cr);
    }
    TRUE
}
unsafe extern "C" fn step(_: Obj) -> Int {
    let Some(p) = player() else { return FALSE };
    p.pixel.frame.set(p.pixel.frame.get().wrapping_add(1));
    gtk_widget_queue_draw(p.pixel.meter);
    TRUE
}
unsafe extern "C" fn clear_banner(_: Obj) -> Int {
    if let Some(p) = player() {
        p.pixel.banner_timer.set(0);
        gtk_revealer_set_reveal_child(p.pixel.banner, FALSE);
        gtk_widget_hide(p.pixel.banner)
    }
    FALSE
}
pub(super) fn completed(old: &Track, new: Option<&Track>, position: i64) -> bool {
    old.length > 0
        && position as f64 / old.length as f64 >= COMPLETE
        && !new.is_some_and(|n| n.title == old.title && n.artist == old.artist)
}
impl Face {
    pub unsafe fn make(standard_scale: Obj) -> Self {
        let root = gtk_overlay_new();
        name(root, "pixel-player");
        let wrap = gtk_box_new(VERTICAL, 0);
        gtk_container_add(root, wrap);
        let empty = gtk_label_new(null());
        language::label(empty, "Nothing playing");
        name(empty, "pixel-empty");
        pack(wrap, empty, true);
        let body = gtk_box_new(HORIZONTAL, 14);
        const CONTENT_MARGIN: Int = 16;
        gtk_widget_set_margin_start(body, CONTENT_MARGIN);
        gtk_widget_set_margin_end(body, CONTENT_MARGIN);
        gtk_widget_set_margin_bottom(body, 7);
        pack(wrap, body, true);
        let cover_button = gtk_button_new();
        name(cover_button, "pixel-cover");
        gtk_widget_set_valign(cover_button, ALIGN_CENTER);
        let cover = crate::icon(LOGO, COVER_SIZE);
        gtk_widget_set_size_request(cover, COVER_SIZE, COVER_SIZE);
        gtk_container_add(cover_button, cover);
        let art_box = gtk_overlay_new();
        gtk_widget_set_valign(art_box, ALIGN_CENTER);
        gtk_container_add(art_box, cover_button);
        let source_icon = crate::icon(LOGO, 18);
        name(source_icon, "pixel-source");
        gtk_widget_set_halign(source_icon, 2);
        gtk_widget_set_valign(source_icon, 2);
        gtk_overlay_add_overlay(art_box, source_icon);
        gtk_overlay_set_overlay_pass_through(art_box, source_icon, TRUE);
        pack(body, art_box, false);
        signal!(cover_button, "clicked", action);
        let column = gtk_box_new(VERTICAL, 1);
        pack(body, column, true);
        gtk_widget_set_valign(column, ALIGN_CENTER);
        let title = label("", "pixel-title");
        pack(column, title, false);
        let credits = gtk_box_new(HORIZONTAL, 6);
        let artist = label("", "pixel-artist");
        pack(credits, artist, false);
        let meter = gtk_drawing_area_new();
        gtk_widget_set_size_request(meter, 16, 14);
        signal!(meter, "draw", equalizer);
        pack(credits, meter, false);
        pack(column, credits, false);
        let progress_row = gtk_box_new(HORIZONTAL, 4);
        let level = label("LV0", "pixel-level");
        pack(progress_row, level, false);
        pack(progress_row, label("EXP", "pixel-exp"), false);
        let scale = gtk_scale_new_with_range(HORIZONTAL, 0., 1., 1.);
        gtk_scale_set_draw_value(scale, FALSE);
        gtk_range_set_adjustment(scale, gtk_range_get_adjustment(standard_scale));
        language::tooltip(scale, "Seek");
        signal!(scale, "draw", segments);
        signal!(scale, "button-press-event", start_seek);
        signal!(scale, "button-release-event", end_seek);
        signal!(scale, "key-release-event", end_seek);
        pack(progress_row, scale, true);
        let time = label("", "pixel-time");
        pack(progress_row, time, false);
        pack(column, progress_row, false);
        let live = label("", "pixel-live");
        language::label(live, "■ LIVE   ON AIR");
        pack(column, live, false);
        let row = gtk_box_new(HORIZONTAL, 6);
        let shuffle = control(row, "media-playlist-shuffle-symbolic", "Shuffle");
        let controls = [
            control(row, "media-skip-backward-symbolic", "Previous"),
            control(row, "media-playback-start-symbolic", "Play"),
            control(row, "media-skip-forward-symbolic", "Next"),
        ];
        name(controls[1], "pixel-play");
        let repeat = control(row, "media-playlist-repeat-symbolic", "Repeat");
        pack(row, super::sleep::button(), false);
        pack(column, row, false);
        let banner = gtk_revealer_new();
        gtk_revealer_set_transition_type(banner, 1);
        gtk_revealer_set_transition_duration(banner, 150);
        gtk_widget_set_halign(banner, ALIGN_CENTER);
        gtk_widget_set_valign(banner, ALIGN_CENTER);
        let badge = gtk_box_new(VERTICAL, 0);
        name(badge, "pixel-banner");
        let message = gtk_label_new(null());
        language::label(message, LEVEL_UP);
        pack(badge, message, false);
        let banner_level = gtk_label_new(null());
        name(banner_level, "banner-level");
        pack(badge, banner_level, false);
        gtk_container_add(banner, badge);
        gtk_overlay_add_overlay(root, banner);
        gtk_overlay_set_overlay_pass_through(root, banner, TRUE);
        Self {
            root,
            cover,
            body,
            empty,
            cover_button,
            source_icon,
            last_desktop: RefCell::new(None),
            title,
            artist,
            level,
            time,
            progress_row,
            live,
            scale,
            meter,
            controls,
            shuffle,
            repeat,
            banner,
            banner_level,
            selected: Cell::new(false),
            score: Cell::new(0),
            beat: Cell::new(0),
            frame: Cell::new(0),
            banner_timer: Cell::new(0),
        }
    }
    pub unsafe fn visible(&self, on: bool) {
        self.selected.set(on);
        gtk_widget_set_visible(self.root, on as Int);
        if !on {
            cancel(&self.beat);
            cancel(&self.banner_timer);
            gtk_revealer_set_reveal_child(self.banner, FALSE);
            gtk_widget_hide(self.banner);
        }
    }
    pub unsafe fn earned(&self, open: bool) {
        let level = self.score.get().saturating_add(1);
        self.score.set(level);
        set(self.level, &format!("LV{level}"));
        if open && self.selected.get() {
            set(self.banner_level, &format!("LV {level}"));
            gtk_widget_show(self.banner);
            gtk_revealer_set_reveal_child(self.banner, TRUE);
            cancel(&self.banner_timer);
            self.banner_timer
                .set(g_timeout_add(BANNER_MS, clear_banner, null_mut()));
        }
    }
    pub unsafe fn no_art(&self) {
        gtk_image_set_from_icon_name(self.cover, cs(LOGO).as_ptr(), GTK_ICON_BUTTON);
        gtk_image_set_pixel_size(self.cover, COVER_SIZE);
    }
    pub unsafe fn position(&self, pos: i64, length: i64) {
        set(self.time, &format!("{}/{}", clock(pos), clock(length)));
        gtk_widget_queue_draw(self.scale);
    }
    pub unsafe fn cover_info(&self, t: &Track) {
        let source = t.source.strip_prefix(MPRIS_PREFIX).unwrap_or(&t.source);
        info(
            self.cover_button,
            &if t.raise {
                format!("{} {source}", language::text("Open"))
            } else {
                source.into()
            },
        );
    }
    pub unsafe fn update(&self, track: Option<&Track>, open: bool) {
        if self.banner_timer.get() == 0 {
            gtk_widget_hide(self.banner);
        }
        gtk_widget_set_visible(self.empty, track.is_none() as Int);
        gtk_widget_set_visible(self.body, track.is_some() as Int);
        let playing = track.is_some_and(|t| t.playing);
        gtk_widget_set_visible(self.meter, playing as Int);
        if playing && open && self.selected.get() {
            if self.beat.get() == 0 {
                self.beat.set(g_timeout_add(BEAT_MS, step, null_mut()));
            }
        } else {
            cancel(&self.beat);
        }
        let Some(t) = track else { return };
        if self.last_desktop.borrow().as_deref() != Some(&t.desktop) {
            set_source_badge(self.source_icon, &t.desktop, 18);
            self.last_desktop.replace(Some(t.desktop.clone()));
        }
        let source = t.source.strip_prefix(MPRIS_PREFIX).unwrap_or(&t.source);
        set(
            self.title,
            if t.title.is_empty() { source } else { &t.title },
        );
        set(
            self.artist,
            if t.artist.is_empty() {
                source
            } else {
                &t.artist
            },
        );
        self.cover_info(t);
        gtk_widget_set_visible(self.progress_row, (t.length > 0) as Int);
        gtk_widget_set_visible(self.live, (t.length <= 0) as Int);
        gtk_widget_set_sensitive(self.scale, t.seek as Int);
        gtk_image_set_from_icon_name(
            gtk_button_get_image(self.controls[1]),
            cs(if playing {
                "media-playback-pause-symbolic"
            } else {
                "media-playback-start-symbolic"
            })
            .as_ptr(),
            GTK_ICON_BUTTON,
        );
        language::tooltip(self.controls[1], if playing { "Pause" } else { "Play" });
        for (&b, on) in self.controls.iter().zip([t.previous, t.toggle, t.next]) {
            gtk_widget_set_sensitive(b, on as Int)
        }
        for b in [self.shuffle, self.repeat] {
            gtk_widget_set_visible(b, t.shuffle.zip(t.repeat).is_some() as Int);
        }
        if let Some((shuffle, repeat)) = t.shuffle.zip(t.repeat) {
            class(self.shuffle, "enabled", shuffle);
            class(self.repeat, "enabled", repeat != Repeat::Off);
            language::tooltip(
                self.repeat,
                match repeat {
                    Repeat::Off => "Repeat off",
                    Repeat::One => "Repeat one",
                    Repeat::All => "Repeat all",
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn level_requires_ninety_percent_then_a_different_song_or_stop() {
        let track = Track {
            title: "Midnight Signal".into(),
            artist: "Studio Circuit".into(),
            length: 200,
            ..Track::default()
        };
        let next = Track {
            title: "Morning Light".into(),
            ..Track::default()
        };
        assert!(!completed(&track, Some(&next), 179));
        assert!(completed(&track, Some(&next), 180));
        assert!(!completed(&track, Some(&track), 199));
        assert!(completed(&track, None, 200));
        assert!(!completed(&Track::default(), None, 200));
    }
}
