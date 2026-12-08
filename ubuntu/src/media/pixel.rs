use self::bus::Repeat;
use super::*;
use crate::{cancel, shelf::state_file, shelf_ui::class};
use std::{
    ffi::CString,
    fs,
    os::unix::{ffi::OsStrExt, fs::DirBuilderExt},
};
const PREF: &str = "notch/player-skin";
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
    fn gtk_box_reorder_child(w: Obj, c: Obj, index: Int);
    fn gtk_menu_button_new() -> Obj;
    fn gtk_menu_new() -> Obj;
    fn gtk_radio_menu_item_new_with_label_from_widget(group: Obj, title: Str) -> Obj;
    fn gtk_check_menu_item_set_active(item: Obj, on: Int);
    fn gtk_check_menu_item_get_active(item: Obj) -> Int;
    fn gtk_menu_shell_append(menu: Obj, item: Obj);
    fn gtk_menu_button_set_popup(button: Obj, menu: Obj);
    fn gtk_widget_get_visible(w: Obj) -> Int;
    fn gtk_widget_set_halign(w: Obj, align: Int);
    fn gtk_widget_set_valign(w: Obj, align: Int);
    fn gtk_image_set_from_gicon(w: Obj, icon: Obj, size: Int);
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
#[link(name = "gio-2.0")]
extern "C" {
    fn g_desktop_app_info_new(id: Str) -> Obj;
    fn g_app_info_get_icon(app: Obj) -> Obj;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_file_set_contents(file: Str, data: Str, length: isize, error: *mut Obj) -> Int;
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_set_source_rgba(c: Obj, r: f64, g: f64, b: f64, a: f64);
    fn cairo_rectangle(c: Obj, x: f64, y: f64, w: f64, h: f64);
    fn cairo_fill(c: Obj);
}
pub(super) struct Face {
    pub root: Obj,
    pub selector: Obj,
    menu: Obj,
    standard_item: Obj,
    pixel_item: Obj,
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
fn stored() -> bool {
    state_file(PREF)
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .is_some_and(|s| s.trim() == "pixel")
}
unsafe fn save(on: bool) -> bool {
    let Ok(path) = state_file(PREF) else {
        return false;
    };
    let Some(dir) = path.parent() else {
        return false;
    };
    if fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .is_err()
    {
        return false;
    }
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    g_file_set_contents(
        path.as_ptr(),
        cs(if on { "pixel" } else { "standard" }).as_ptr(),
        -1,
        null_mut(),
    ) != FALSE
}
unsafe extern "C" fn select(w: Obj, _: Obj) {
    let Some(p) = player() else { return };
    if gtk_check_menu_item_get_active(w) == FALSE {
        return;
    }
    let on = w == p.pixel.pixel_item;
    if on == p.pixel.selected.get() {
        return;
    }
    if !save(on) {
        info(p.pixel.selector, "Could not save player style");
        gtk_check_menu_item_set_active(
            if p.pixel.selected.get() {
                p.pixel.pixel_item
            } else {
                p.pixel.standard_item
            },
            TRUE,
        );
        return;
    }
    p.pixel.selected.set(on);
    if let Some(u) = crate::ui() {
        crate::set_open(u, u.expanded.get());
    }
    info(p.pixel.selector, "Player style");
    p.pixel.visible(p);
    if let Some(t) = p.state.borrow().as_ref() {
        p.pixel.update(Some(t), p.open.get());
    } else {
        p.pixel.update(None, p.open.get());
    }
    update_position(p);
}
unsafe fn control(row: Obj, symbol: &str, title: &str) -> Obj {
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
pub(super) unsafe fn choosing() -> bool {
    player().is_some_and(|p| gtk_widget_get_visible(p.pixel.menu) != FALSE)
}
pub(super) fn completed(old: &Track, new: Option<&Track>, position: i64) -> bool {
    old.length > 0
        && position as f64 / old.length as f64 >= COMPLETE
        && !new.is_some_and(|n| n.title == old.title && n.artist == old.artist)
}
impl Face {
    pub unsafe fn make(header: Obj, standard_scale: Obj) -> Self {
        let selected = stored();
        let selector = gtk_menu_button_new();
        info(selector, "Player style");
        gtk_button_set_image(selector, crate::icon("applications-graphics-symbolic", 16));
        let menu = gtk_menu_new();
        let standard_item =
            gtk_radio_menu_item_new_with_label_from_widget(null_mut(), cs("Standard").as_ptr());
        let pixel_item =
            gtk_radio_menu_item_new_with_label_from_widget(standard_item, cs("Pixel").as_ptr());
        gtk_check_menu_item_set_active(if selected { pixel_item } else { standard_item }, TRUE);
        for item in [standard_item, pixel_item] {
            gtk_menu_shell_append(menu, item);
            gtk_widget_show(item);
            signal!(item, "toggled", select);
        }
        gtk_menu_button_set_popup(selector, menu);
        pack(header, selector, false);
        gtk_box_reorder_child(header, selector, 1);
        let root = gtk_overlay_new();
        name(root, "pixel-player");
        let wrap = gtk_box_new(VERTICAL, 0);
        gtk_container_add(root, wrap);
        let empty = gtk_label_new(cs("Nothing playing").as_ptr());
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
        info(scale, "Seek");
        signal!(scale, "draw", segments);
        signal!(scale, "button-press-event", start_seek);
        signal!(scale, "button-release-event", end_seek);
        signal!(scale, "key-release-event", end_seek);
        pack(progress_row, scale, true);
        let time = label("", "pixel-time");
        pack(progress_row, time, false);
        pack(column, progress_row, false);
        let live = label("■ LIVE   ON AIR", "pixel-live");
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
        pack(column, row, false);
        let banner = gtk_revealer_new();
        gtk_revealer_set_transition_type(banner, 1);
        gtk_revealer_set_transition_duration(banner, 150);
        gtk_widget_set_halign(banner, ALIGN_CENTER);
        gtk_widget_set_valign(banner, ALIGN_CENTER);
        let badge = gtk_box_new(VERTICAL, 0);
        name(badge, "pixel-banner");
        pack(badge, gtk_label_new(cs(LEVEL_UP).as_ptr()), false);
        let banner_level = gtk_label_new(null());
        name(banner_level, "banner-level");
        pack(badge, banner_level, false);
        gtk_container_add(banner, badge);
        gtk_overlay_add_overlay(root, banner);
        gtk_overlay_set_overlay_pass_through(root, banner, TRUE);
        Self {
            root,
            selector,
            menu,
            standard_item,
            pixel_item,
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
            selected: Cell::new(selected),
            score: Cell::new(0),
            beat: Cell::new(0),
            frame: Cell::new(0),
            banner_timer: Cell::new(0),
        }
    }
    pub unsafe fn visible(&self, p: &Player) {
        let open = p.open.get();
        gtk_widget_set_visible(self.selector, open as Int);
        gtk_widget_set_visible(p.standard, (open && !self.selected.get()) as Int);
        gtk_widget_set_visible(self.root, (open && self.selected.get()) as Int);
        if !open || !self.selected.get() {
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
            let desktop = &t.desktop;
            let app = if !desktop.is_empty() && !desktop.contains('/') {
                g_desktop_app_info_new(cs(&format!("{desktop}.desktop")).as_ptr())
            } else {
                null_mut()
            };
            let icon = if app.is_null() {
                null_mut()
            } else {
                g_app_info_get_icon(app)
            };
            gtk_widget_set_visible(self.source_icon, (!icon.is_null()) as Int);
            if !icon.is_null() {
                gtk_image_set_from_gicon(self.source_icon, icon, GTK_ICON_BUTTON);
                gtk_image_set_pixel_size(self.source_icon, 18);
            }
            if !app.is_null() {
                g_object_unref(app)
            }
            self.last_desktop.replace(Some(desktop.clone()));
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
        info(
            self.cover_button,
            &if t.raise {
                format!("Open {source}")
            } else {
                source.into()
            },
        );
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
        info(self.controls[1], if playing { "Pause" } else { "Play" });
        for (&b, on) in self.controls.iter().zip([t.previous, t.toggle, t.next]) {
            gtk_widget_set_sensitive(b, on as Int)
        }
        for b in [self.shuffle, self.repeat] {
            gtk_widget_set_visible(b, t.shuffle.zip(t.repeat).is_some() as Int);
        }
        if let Some((shuffle, repeat)) = t.shuffle.zip(t.repeat) {
            class(self.shuffle, "enabled", shuffle);
            class(self.repeat, "enabled", repeat != Repeat::Off);
            info(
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
