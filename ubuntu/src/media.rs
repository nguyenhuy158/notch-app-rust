mod bus;
pub(crate) mod lyrics;
mod cassette;
pub(crate) use cassette::drawing::Canvas as TapeCanvas;
mod pixel;
pub(crate) mod skin;
pub(crate) mod sleep;
pub(crate) mod vangogh;
pub(crate) use vangogh::decode as artwork;
pub(crate) mod wings;
use self::bus::{Command, Repeat, Track, Watch};
use crate::{gtk::*, info, language, name, pack};
use std::{
    cell::{Cell, RefCell},
    ffi::c_char,
    ptr::{null, null_mut},
    sync::mpsc,
    time::Instant,
};

const LOGO: &str = "audio-x-generic-symbolic";
const COVER: i32 = 74;
const MICRO: f64 = 1_000_000.;
const TICK: u32 = 1000;
const ELLIPSIZE_END: i32 = 3;
const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_label_set_text(w: Obj, text: Str);
    fn gtk_label_set_ellipsize(w: Obj, mode: Int);
    fn gtk_label_set_max_width_chars(w: Obj, n: Int);
    fn gtk_scale_new_with_range(orientation: Int, min: f64, max: f64, step: f64) -> Obj;
    fn gtk_scale_set_draw_value(w: Obj, draw: Int);
    fn gtk_range_get_value(w: Obj) -> f64;
    fn gtk_range_set_value(w: Obj, v: f64);
    fn gtk_range_set_range(w: Obj, min: f64, max: f64);
    fn gtk_widget_set_sensitive(w: Obj, enabled: Int);
    fn gtk_image_set_from_pixbuf(w: Obj, pixbuf: Obj);
    fn gtk_image_set_from_icon_name(w: Obj, icon: Str, size: Int);
    fn gtk_image_set_from_gicon(w: Obj, icon: Obj, size: Int);
    fn gtk_button_get_image(w: Obj) -> Obj;
}
#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    fn gdk_pixbuf_get_width(image: Obj) -> Int;
    fn gdk_pixbuf_get_height(image: Obj) -> Int;
    fn gdk_pixbuf_new_subpixbuf(image: Obj, x: Int, y: Int, w: Int, h: Int) -> Obj;
    fn gdk_pixbuf_scale_simple(image: Obj, w: Int, h: Int, interpolation: Int) -> Obj;
    fn gdk_pixbuf_new_from_file_at_scale(
        path: Str,
        w: Int,
        h: Int,
        aspect: Int,
        error: *mut Obj,
    ) -> Obj;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(f: Idle, data: Obj) -> UInt;
    fn g_filename_from_uri(uri: Str, host: *mut *mut c_char, error: *mut Obj) -> *mut c_char;
    fn g_free(p: Obj);
}
enum Work {
    Read(String),
    Send(String, String, Command),
}
enum Result {
    Read(Option<Track>),
    Sent,
}
struct Player {
    lyrics: lyrics::Panel,
    standard: Obj,
    pixel: pixel::Face,
    cassette: cassette::Face,
    vangogh: vangogh::Face,
    skin: skin::Selector,
    observed: Cell<bool>,
    root: Obj,
    cover: Obj,
    cover_button: Obj,
    title: Obj,
    artist: Obj,
    scale: Obj,
    time: Obj,
    controls: [Obj; 3],
    shuffle: Obj,
    repeat: Obj,
    worker: mpsc::Sender<Work>,
    open: Cell<bool>,
    observing: Cell<bool>,
    collapsed: Cell<bool>,
    pending: Cell<bool>,
    changed: Cell<bool>,
    dragging: Cell<bool>,
    tick: Cell<u32>,
    watch: RefCell<Option<Watch>>,
    state: RefCell<Option<Track>>,
    at: Cell<Instant>,
    art: RefCell<Option<String>>,
}
thread_local! {static PLAYER:Cell<*const Player>=const{Cell::new(null())};}
fn player() -> Option<&'static Player> {
    unsafe { PLAYER.get().as_ref() }
}
fn clock(us: i64) -> String {
    let seconds = us.max(0) / MICRO as i64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
unsafe fn label(text: &str, role: &str) -> Obj {
    let l = gtk_label_new(cs(text).as_ptr());
    gtk_label_set_xalign(l, 0.);
    gtk_label_set_ellipsize(l, ELLIPSIZE_END);
    gtk_label_set_max_width_chars(l, 36);
    name(l, role);
    l
}
unsafe fn set(w: Obj, s: &str) {
    gtk_label_set_text(w, cs(s).as_ptr());
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_desktop_app_info_new(id: Str) -> Obj;
    fn g_app_info_get_icon(app: Obj) -> Obj;
}
unsafe fn set_source_badge(widget: Obj, desktop: &str, size: Int) {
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
    gtk_widget_set_visible(widget, (!icon.is_null()) as Int);
    if !icon.is_null() {
        gtk_image_set_from_gicon(widget, icon, GTK_ICON_BUTTON);
        gtk_image_set_pixel_size(widget, size);
    }
    if !app.is_null() {
        g_object_unref(app)
    }
}
unsafe fn art(p: &Player, uri: &str) {
    if p.art.borrow().as_deref() == Some(uri) {
        return;
    }
    *p.art.borrow_mut() = Some(uri.into());
    if uri.starts_with("file://") {
        let mut host = null_mut();
        let path = g_filename_from_uri(cs(uri).as_ptr(), &mut host, null_mut());
        let local = host.is_null() || std::ffi::CStr::from_ptr(host).to_bytes() == b"localhost";
        g_free(host.cast());
        if !path.is_null() {
            let cover_size = if p.lyrics.reader.get().is_some() { lyrics::fullscreen::COVER } else { COVER };
            let decode_size = cover_size.max(vangogh::COVER_SIZE);
            let image = if local {
                gdk_pixbuf_new_from_file_at_scale(
                    path,
                    decode_size,
                    decode_size,
                    TRUE,
                    null_mut(),
                )
            } else {
                null_mut()
            };
            g_free(path.cast());
            if !image.is_null() {
                let (w, h) = (gdk_pixbuf_get_width(image), gdk_pixbuf_get_height(image));
                if w > 0 && h > 0 {
                    const BILINEAR: Int = 2;
                    let longest = w.max(h);
                    let standard = gdk_pixbuf_scale_simple(
                        image,
                        (w * cover_size / longest).max(1),
                        (h * cover_size / longest).max(1),
                        BILINEAR,
                    );
                    if !standard.is_null() {
                        gtk_image_set_from_pixbuf(p.cover, standard);
                        g_object_unref(standard);
                    }
                    let edge = w.min(h);
                    let square =
                        gdk_pixbuf_new_subpixbuf(image, (w - edge) / 2, (h - edge) / 2, edge, edge);
                    wings::artwork(square);
                    p.vangogh.art(square);
                    let pixel = gdk_pixbuf_scale_simple(
                        square,
                        pixel::COVER_SIZE,
                        pixel::COVER_SIZE,
                        BILINEAR,
                    );
                    if !pixel.is_null() {
                        gtk_image_set_from_pixbuf(p.pixel.cover, pixel);
                        g_object_unref(pixel);
                    }
                    g_object_unref(square);
                }
                g_object_unref(image);
                return;
            }
        }
    }
    wings::artwork(null_mut());
    p.vangogh.art(null_mut());
    gtk_image_set_from_icon_name(p.cover, cs(LOGO).as_ptr(), GTK_ICON_BUTTON);
    p.pixel.no_art();
    gtk_image_set_pixel_size(p.cover, COVER);
}
fn refresh(p: &Player) {
    if p.observing.get() {
        if p.pending.replace(true) {
            p.changed.set(true);
        } else {
            let preferred = p
                .state
                .borrow()
                .as_ref()
                .map(|t| t.source.clone())
                .unwrap_or_default();
            let _ = p.worker.send(Work::Read(preferred));
        }
    }
}
unsafe extern "C" fn notice(_: Obj, _: Str, _: Str, _: Str, _: Str, _: Obj, _: Obj) {
    if let Some(p) = player() {
        refresh(p);
    }
}
unsafe extern "C" fn complete(ptr: Obj) -> Int {
    let result = *Box::from_raw(ptr.cast::<Result>());
    if let Some(p) = player() {
        match result {
            Result::Read(track) => {
                p.pending.set(false);
                if p.observing.get() {
                    render(p, track);
                    if p.changed.replace(false) {
                        refresh(p);
                    }
                }
            }
            Result::Sent => refresh(p),
        }
    }
    FALSE
}
fn estimated(p: &Player, t: &Track) -> i64 {
    let elapsed = if t.playing {
        p.at.get().elapsed().as_secs_f64() * t.rate * MICRO
    } else {
        0.
    };
    t.position.saturating_add(elapsed as i64).clamp(0, t.length)
}
unsafe fn update_position(p: &Player) {
    let state = p.state.borrow();
    let Some(t) = state.as_ref() else {
        return;
    };
    if t.length <= 0 {
        return;
    }
    let pos = if p.dragging.get() {
        (gtk_range_get_value(p.scale) * MICRO) as i64
    } else {
        estimated(p, t)
    };
    if !p.dragging.get() {
        gtk_range_set_value(p.scale, pos as f64 / MICRO);
    }
    if p.pixel.selected.get() {
        p.pixel.position(pos, t.length);
    }
    p.vangogh.position(pos, t.length);
    p.lyrics.position(pos as f64 / MICRO);
    if let Some(reader) = p.lyrics.reader.get() { reader.redraw(); }
    set(p.time, &format!("{} / {}", clock(pos), clock(t.length)));
}
unsafe extern "C" fn progress(_: Obj) -> Int {
    if let Some(p) = player() {
        update_position(p);
    }
    TRUE
}
unsafe fn stop_progress(p: &Player) {
    let id = p.tick.replace(0);
    if id != 0 {
        g_source_remove(id);
    }
}
unsafe fn button(symbol: &str, title: &'static str) -> Obj {
    let widget = crate::button(symbol, title);
    language::tooltip(widget, title);
    widget
}
pub(crate) unsafe fn language_changed() {
    if let Some(p) = player() {
        let state = p.state.borrow();
        let empty = Track::default();
        let t = state.as_ref().unwrap_or(&empty);
        describe(p, t, state.is_none());
        p.pixel.cover_info(t);
        p.cassette.redraw();
    }
}
unsafe fn describe(p: &Player, t: &Track, empty: bool) {
    let source = t.source.strip_prefix(MPRIS_PREFIX).unwrap_or(&t.source);
    set(
        p.title,
        if empty {
            language::text("Nothing playing")
        } else if t.title.is_empty() {
            source
        } else {
            &t.title
        },
    );
    set(
        p.artist,
        if empty {
            language::text("Start playback in a media app")
        } else if t.artist.is_empty() {
            source
        } else {
            &t.artist
        },
    );
    gtk_widget_set_sensitive(p.cover_button, t.raise as Int);
    info(
        p.cover_button,
        &if t.raise {
            format!("{} {source}", language::text("Open"))
        } else {
            language::text("Album artwork").into()
        },
    );
    if !empty && t.length <= 0 { set(p.time, language::text("Live")); }
}
unsafe fn render(p: &Player, track: Option<Track>) {
    if p.observed.replace(p.open.get()) {
        if let Some(old) = p.state.borrow().as_ref() {
            if pixel::completed(old, track.as_ref(), estimated(p, old)) {
                p.pixel.earned(p.open.get());
            }
        }
    }
    p.pixel.update(track.as_ref(), p.open.get());
    p.cassette.update(track.as_ref(), p);
    p.vangogh.update(track.as_ref());
    let rest = Track::default();
    let t = track.as_ref().unwrap_or(&rest);
    let empty = track.is_none();
    if p.state.borrow().as_ref().map(|s| (&s.source, &s.track_id))
        != track.as_ref().map(|s| (&s.source, &s.track_id))
    {
        p.dragging.set(false);
    }
    describe(p, t, empty);
    art(p, &t.art);
    let playing = t.playing;
    gtk_image_set_from_icon_name(
        gtk_button_get_image(p.controls[1]),
        cs(if playing {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        })
        .as_ptr(),
        GTK_ICON_BUTTON,
    );
    language::tooltip(p.controls[1], if playing { "Pause" } else { "Play" });
    for (&b, enabled) in p.controls.iter().zip([t.previous, t.toggle, t.next]) {
        gtk_widget_set_sensitive(b, enabled as i32);
    }
    for (button, enabled, label) in [
        (
            p.shuffle,
            t.shuffle,
            if t.shuffle == Some(true) {
                "Shuffle on"
            } else {
                "Shuffle off"
            },
        ),
        (
            p.repeat,
            t.repeat.map(|mode| mode != Repeat::Off),
            match t.repeat {
                Some(Repeat::All) => "Repeat all",
                Some(Repeat::One) => "Repeat one",
                _ => "Repeat off",
            },
        ),
    ] {
        gtk_widget_set_visible(button, enabled.is_some() as Int);
        name(
            button,
            if enabled == Some(true) {
                "playback-mode-on"
            } else {
                "playback-mode-off"
            },
        );
        language::tooltip(button, label);
    }
    let repeat_icon = if t.repeat == Some(Repeat::One) {
        "media-playlist-repeat-song-symbolic"
    } else {
        "media-playlist-repeat-symbolic"
    };
    gtk_image_set_from_icon_name(
        gtk_button_get_image(p.repeat),
        cs(repeat_icon).as_ptr(),
        GTK_ICON_BUTTON,
    );
    gtk_widget_set_sensitive(p.scale, t.seek as i32);
    gtk_widget_set_visible(p.scale, (t.length > 0) as i32);
    gtk_widget_set_visible(p.time, !empty as i32);
    if t.length > 0 {
        gtk_range_set_range(p.scale, 0., (t.length as f64 / MICRO).max(0.001));
    } else {
        set(p.time, language::text("Live"));
    }
    let timed = (p.open.get() || p.lyrics.reader.get().is_some()) && playing && t.length > 0;
    sleep::track(track.as_ref());
    wings::playback(track.as_ref());
    p.state.replace(track);
    p.lyrics.refresh(p);
    p.skin.display(p);
    p.at.set(Instant::now());
    update_position(p);
    if timed && p.tick.get() == 0 {
        p.tick.set(g_timeout_add(TICK, progress, null_mut()));
    } else if !timed {
        stop_progress(p);
    }
}
unsafe extern "C" fn transport(w: Obj, _: Obj) {
    if let Some(p) = player() {
        let t = p.state.borrow();
        let Some(t) = t.as_ref() else {
            return;
        };
        let cmd = if w == p.cover_button {
            if !t.raise {
                return;
            }
            Command::Raise
        } else if w == p.shuffle {
            let Some(on) = t.shuffle else {
                return;
            };
            Command::Shuffle(!on)
        } else if w == p.repeat {
            let Some(mode) = t.repeat else {
                return;
            };
            Command::Loop(mode.next())
        } else if w == p.controls[0] {
            Command::Previous
        } else if w == p.controls[1] {
            Command::Toggle
        } else {
            Command::Next
        };
        let _ = p
            .worker
            .send(Work::Send(t.source.clone(), t.track_id.clone(), cmd));
    }
}
unsafe extern "C" fn start_seek(_: Obj, _: Obj, _: Obj) -> Int {
    if let Some(p) = player() {
        p.dragging.set(true);
    }
    FALSE
}
unsafe extern "C" fn end_seek(_: Obj, _: Obj, _: Obj) -> Int {
    if let Some(p) = player() {
        let t = p.state.borrow();
        if let Some(t) = t.as_ref().filter(|t| t.seek) {
            let pos = (gtk_range_get_value(p.scale) * MICRO) as i64;
            let _ = p.worker.send(Work::Send(
                t.source.clone(),
                t.track_id.clone(),
                Command::Seek(pos.clamp(0, t.length)),
            ));
        }
        p.dragging.set(false);
    }
    FALSE
}
pub unsafe fn make(header: Obj) -> Obj {
    let root = gtk_box_new(VERTICAL, 0);
    let standard = gtk_box_new(HORIZONTAL, 14);
    name(standard, "music");
    pack(root, standard, true);
    let cover = crate::icon(LOGO, COVER);
    gtk_widget_set_size_request(cover, COVER, COVER);
    let cover_button = gtk_button_new();
    name(cover_button, "standard-cover");
    gtk_widget_set_valign(cover_button, crate::ALIGN_CENTER);
    gtk_widget_set_sensitive(cover_button, FALSE);
    gtk_container_add(cover_button, cover);
    signal!(cover_button, "clicked", transport);
    pack(standard, cover_button, false);
    let column = gtk_box_new(VERTICAL, 2);
    pack(standard, column, true);
    let title = label("Nothing playing", "track-title");
    let artist = label("Start playback in a media app", "track-artist");
    pack(column, title, false);
    pack(column, artist, false);
    let row = gtk_box_new(HORIZONTAL, 6);
    let controls = [
        button("media-skip-backward-symbolic", "Previous"),
        button("media-playback-start-symbolic", "Play"),
        button("media-skip-forward-symbolic", "Next"),
    ];
    let shuffle = button("media-playlist-shuffle-symbolic", "Shuffle off");
    let repeat = button("media-playlist-repeat-symbolic", "Repeat off");
    for b in [shuffle, controls[0], controls[1], controls[2], repeat] {
        signal!(b, "clicked", transport);
        pack(row, b, false);
    }
    pack(row, sleep::button(), false);
    let time = label("", "track-time");
    pack(row, time, false);
    pack(column, row, false);
    let scale = gtk_scale_new_with_range(HORIZONTAL, 0., 1., 1.);
    gtk_scale_set_draw_value(scale, FALSE);
    language::tooltip(scale, "Seek");
    pack(column, scale, false);
    signal!(scale, "button-press-event", start_seek);
    signal!(scale, "button-release-event", end_seek);
    signal!(scale, "key-release-event", end_seek);
    let skin = skin::Selector::make(header);
    let vangogh = vangogh::Face::make(
        scale,
        title,
        artist,
        [shuffle, controls[0], controls[1], controls[2], repeat],
    );
    pack(root, vangogh.root, true);
    let cassette = cassette::Face::make();
    pack(root, cassette.root, true);
    let pixel = pixel::Face::make(scale);
    pack(root, pixel.root, true);
    let lyrics = lyrics::Panel::new(header, root);
    let (tx, rx) = mpsc::channel::<Work>();
    std::thread::spawn(move || {
        for job in rx {
            let result = match job {
                Work::Read(preferred) => Result::Read(bus::read(&preferred)),
                Work::Send(src, id, cmd) => {
                    bus::send(&src, &id, cmd);
                    Result::Sent
                }
            };
            g_idle_add(complete, Box::into_raw(Box::new(result)).cast());
        }
    });
    let p = Box::leak(Box::new(Player {
        lyrics,
        root,
        standard,
        pixel,
        cassette,
        vangogh,
        skin,
        observed: Cell::new(false),
        cover,
        cover_button,
        title,
        artist,
        scale,
        time,
        controls,
        shuffle,
        repeat,
        worker: tx,
        open: Cell::new(false),
        observing: Cell::new(false),
        collapsed: Cell::new(false),
        pending: Cell::new(false),
        changed: Cell::new(false),
        dragging: Cell::new(false),
        tick: Cell::new(0),
        watch: RefCell::new(None),
        state: RefCell::new(None),
        at: Cell::new(Instant::now()),
        art: RefCell::new(None),
    }));
    PLAYER.set(p);
    render(p, None);
    root
}
pub(crate) fn current_skin() -> skin::Skin {
    player().map_or(skin::Skin::Standard, |p| p.skin.selected.get())
}
pub(crate) fn pet_playing() -> bool {
    player().is_some_and(|p| p.state.borrow().as_ref().is_some_and(|t| t.playing))
}
pub(crate) fn pet_visibility_changed() {
    if let Some(p) = player() {
        update_observation(p);
    }
}
pub fn dragging_tape() -> bool {
    player().is_some_and(|p| p.cassette.dragging() || (p.vangogh.visible.get() && p.dragging.get()))
}
pub unsafe fn choosing_style() -> bool {
    player().is_some_and(|p| p.skin.choosing()) || sleep::menu_open()
}
fn update_observation(p: &Player) {
    let observe = p.open.get() || p.lyrics.reader.get().is_some() || p.collapsed.get() || sleep::active() || crate::pet::visible();
    if p.observing.replace(observe) == observe {
        return;
    }
    if observe {
        unsafe {
            *p.watch.borrow_mut() = Watch::new(notice);
        }
        refresh(p);
    } else {
        p.watch.borrow_mut().take();
        p.changed.set(false);
    }
}
pub unsafe fn visible(show: bool, collapsed: bool) {
    let Some(p) = player() else { return };
    gtk_widget_set_visible(p.root, show as i32);
    p.collapsed.set(collapsed);
    wings::collapsed(collapsed);
    let opening = p.open.replace(show) != show && show;
    p.lyrics.refresh(p);
    p.skin.display(p);
    let was = p.observing.get();
    update_observation(p);
    if opening && was {
        refresh(p);
    }
    if !show && p.lyrics.reader.get().is_none() {
        p.observed.set(false);
        p.dragging.set(false);
        stop_progress(p);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn elapsed_uses_mpris_microseconds() {
        assert_eq!(clock(-20), "0:00");
        assert_eq!(clock(83_500_000), "1:23");
    }
}
