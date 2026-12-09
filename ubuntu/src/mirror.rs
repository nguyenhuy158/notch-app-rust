mod detector;
mod guide;
mod instant;
mod pixel;
use crate::language;
use crate::media::skin::Skin;
use crate::{gtk::*, icon, name, pack};
use std::{
    cell::Cell,
    ptr::{null, null_mut},
};

const OPEN_MIRROR: (i32, i32) = (530, 210);
const OPEN_THEMED: (i32, i32) = (580, 210);
pub(super) fn painted_visible() -> bool {
    panel().is_some_and(|p| p.open.get() && p.selfie.skin.get() == Skin::VanGogh)
}
pub(super) fn size() -> (i32, i32) {
    if matches!(
        crate::media::current_skin(),
        Skin::Pixel | Skin::VanGogh | Skin::Cassette
    ) {
        OPEN_THEMED
    } else {
        OPEN_MIRROR
    }
}
const PREVIEW: (i32, i32) = (256, 144);
const CAMERA_ICON: &str = "camera-web-symbolic";
const FLIP_ICON: &str = "object-flip-horizontal-symbolic";
const STATE_NULL: Int = 1;
const STATE_PLAYING: Int = 4;
const STATE_FAILED: Int = 0;
const ORIENTATION_MIRROR: Int = 4;
const ORIENTATION_IDENTITY: Int = 0;
const DIRECTION: &str = "video-direction";
const FLIP: &str = "flip";
const SINK: &str = "preview";
const OFF: &str = "Turn on the camera";
const ERROR: &str = "Camera unavailable. Try again";
const NORMAL: &str = "Flip: true view";
const MIRRORED: &str = "Flip: mirror";
#[cfg(feature = "fixture-camera")]
const SOURCE: &str = "videotestsrc is-live=true pattern=smpte";
#[cfg(not(feature = "fixture-camera"))]
const SOURCE: &str = "v4l2src";

#[link(name = "gstreamer-1.0")]
extern "C" {
    fn gst_init_check(argc: *mut Int, argv: *mut *mut Str, error: *mut Obj) -> Int;
    fn gst_parse_launch(description: Str, error: *mut Obj) -> Obj;
    fn gst_bin_get_by_name(bin: Obj, name: Str) -> Obj;
    fn gst_element_get_bus(element: Obj) -> Obj;
    fn gst_element_set_state(element: Obj, state: Int) -> Int;
    fn gst_bus_add_signal_watch(bus: Obj);
    fn gst_bus_remove_signal_watch(bus: Obj);
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_get(o: Obj, first: Str, ...);
    fn g_object_set(o: Obj, first: Str, ...);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_error_free(e: Obj);
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_container_remove(parent: Obj, widget: Obj);
    fn gtk_widget_get_window(w: Obj) -> Obj;
    fn gtk_widget_set_valign(w: Obj, align: Int);
}

struct Stream {
    pipeline: Obj,
    flip: Obj,
    bus: Obj,
    widget: Obj,
    frame: Obj,
    pixels: Obj,
    guide_sink: Obj,
}
impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            gst_bus_remove_signal_watch(self.bus);
            gst_element_set_state(self.pipeline, STATE_NULL);
            gtk_container_remove(self.frame, self.widget);
            if !self.pixels.is_null() {
                g_object_unref(self.pixels);
            }
            for o in [
                self.widget,
                self.bus,
                self.flip,
                self.guide_sink,
                self.pipeline,
            ] {
                g_object_unref(o);
            }
        }
    }
}
impl Stream {
    unsafe fn new(frame: Obj, filtered: bool) -> Option<Self> {
        if gst_init_check(null_mut(), null_mut(), null_mut()) == FALSE {
            return None;
        }
        let sink_type = if filtered {
            "gdkpixbufsink post-messages=true"
        } else {
            "gtksink"
        };
        let (width, height, rate) =
            if filtered && matches!(crate::media::current_skin(), Skin::Cassette | Skin::VanGogh) {
                pixel::PHOTO_VIDEO
            } else {
                (PREVIEW.0, PREVIEW.1, 15)
            };
        #[cfg(feature = "fixture-camera")]
        let source = if std::env::var_os("NOTCH_FIXTURE_STILL").is_some() {
            "filesrc location=frame.png ! pngdec ! imagefreeze is-live=true"
        } else {
            SOURCE
        };
        #[cfg(not(feature = "fixture-camera"))]
        let source = SOURCE;
        let (camera_width, camera_height) = (width.max(guide::WIDTH), height.max(guide::HEIGHT));
        let branch = guide::BRANCH;
        let launch=format!("{source} ! decodebin ! videoconvert ! videoscale ! videorate ! video/x-raw,width={camera_width},height={camera_height},framerate={rate}/1,pixel-aspect-ratio=1/1 ! tee name=raw raw. ! queue max-size-buffers=2 leaky=downstream ! videoscale ! video/x-raw,width={width},height={height} ! videoflip name={FLIP} ! videoconvert ! {sink_type} name={SINK} sync=false enable-last-sample=false raw. ! {branch}");
        let mut error = null_mut();
        let pipeline = gst_parse_launch(cs(&launch).as_ptr(), &mut error);
        if !error.is_null() {
            g_error_free(error);
            if !pipeline.is_null() {
                g_object_unref(pipeline);
            }
            return None;
        }
        if pipeline.is_null() {
            return None;
        }
        let guide_sink = gst_bin_get_by_name(pipeline, cs(guide::SINK).as_ptr());
        let flip = gst_bin_get_by_name(pipeline, cs(FLIP).as_ptr());
        let sink = gst_bin_get_by_name(pipeline, cs(SINK).as_ptr());
        let bus = gst_element_get_bus(pipeline);
        let mut widget: Obj = null_mut();
        let pixels = if !sink.is_null() && filtered {
            widget = pixel::image();
            sink
        } else {
            if !sink.is_null() {
                g_object_get(sink, cs("widget").as_ptr(), &mut widget, null::<i8>());
                g_object_unref(sink);
            }
            null_mut()
        };
        if guide_sink.is_null() || flip.is_null() || bus.is_null() || widget.is_null() {
            for o in [flip, bus, widget, pipeline, pixels, guide_sink]
                .into_iter()
                .filter(|o| !o.is_null())
            {
                g_object_unref(o);
            }
            return None;
        }
        gtk_container_add(frame, widget);
        gtk_widget_show(widget);
        signal!(bus, "message::error", ended);
        signal!(bus, "message::eos", ended);
        if filtered {
            signal!(bus, "message::element", pixel::new_frame);
        }
        gst_bus_add_signal_watch(bus);
        Some(Self {
            pixels,
            guide_sink,
            pipeline,
            flip,
            bus,
            widget,
            frame,
        })
    }
    unsafe fn set_flip(&self, mirror: bool) {
        let dir = if mirror {
            ORIENTATION_MIRROR
        } else {
            ORIENTATION_IDENTITY
        };
        g_object_set(self.flip, cs(DIRECTION).as_ptr(), dir, null::<i8>());
    }
}
struct Panel {
    root: Obj,
    frame: Obj,
    gate: Obj,
    gate_label: Obj,
    flip_text: Obj,
    flip_button: Obj,
    stop: Obj,
    selfie: pixel::Controls,
    guide: guide::Guide,
    note: Obj,
    meeting_title: Obj,
    meeting_time: std::cell::RefCell<String>,
    join: Obj,
    join_label: Obj,
    open: Cell<bool>,
    mirrored: Cell<bool>,
    stream: std::cell::RefCell<Option<Stream>>,
}
thread_local! {static PANEL:Cell<*const Panel>=const{Cell::new(null())};}
fn panel() -> Option<&'static Panel> {
    unsafe { PANEL.get().as_ref() }
}
unsafe fn reset(p: &Panel, label: &'static str) {
    p.guide.stop();
    p.stream.borrow_mut().take();
    instant::clear();
    p.selfie.clear();
    let time = p.meeting_time.borrow();
    if !time.is_empty() {
        gtk_label_set_text(p.note, cs(&time).as_ptr());
    }
    language::label(p.gate_label, label);
    language::tooltip(p.gate, label);
    gtk_widget_show(p.gate);
    gtk_widget_hide(p.stop);
}
unsafe extern "C" fn ended(bus: Obj, _message: Obj, _: Obj) {
    if let Some(p) = panel() {
        let current = p.stream.borrow().as_ref().is_some_and(|s| s.bus == bus);
        if current {
            reset(p, ERROR);
        }
    }
}
unsafe extern "C" fn start(_: Obj, _: Obj) {
    let Some(p) = panel() else { return };
    if !p.open.get() || p.stream.borrow().is_some() {
        return;
    }
    let Some(stream) = Stream::new(p.frame, p.selfie.active()) else {
        reset(p, ERROR);
        return;
    };
    stream.set_flip(p.mirrored.get());
    if gst_element_set_state(stream.pipeline, STATE_PLAYING) == STATE_FAILED {
        drop(stream);
        reset(p, ERROR);
        return;
    }
    *p.stream.borrow_mut() = Some(stream);
    p.guide.start();
    gtk_widget_hide(p.gate);
    gtk_widget_show(p.stop);
    p.selfie.show_controls();
}
unsafe extern "C" fn stop(_: Obj, _: Obj) {
    if let Some(p) = panel() {
        reset(p, OFF);
    }
}
unsafe extern "C" fn flip(_: Obj, _: Obj) {
    if let Some(p) = panel() {
        let mirror = !p.mirrored.get();
        p.mirrored.set(mirror);
        language::tooltip(p.flip_button, if mirror { MIRRORED } else { NORMAL });
        if let Some(stream) = p.stream.borrow().as_ref() {
            stream.set_flip(mirror);
        }
        language::label(p.flip_text, if mirror { MIRRORED } else { NORMAL });
    }
}
unsafe fn action(symbol: &str, text: &'static str) -> (Obj, Obj) {
    let button = gtk_button_new();
    language::tooltip(button, text);
    let row = gtk_box_new(HORIZONTAL, 6);
    pack(row, icon(symbol, 14), false);
    let label = gtk_label_new(null_mut());
    language::label(label, text);
    pack(row, label, false);
    gtk_container_add(button, row);
    (button, label)
}
pub unsafe fn make() -> Obj {
    let root = gtk_box_new(HORIZONTAL, 14);
    name(root, "mirror");
    let frame = gtk_box_new(VERTICAL, 0);
    name(frame, "mirror-preview");
    gtk_widget_set_size_request(frame, PREVIEW.0, PREVIEW.1);
    let gate = gtk_button_new();
    language::tooltip(gate, OFF);
    let prompt = gtk_box_new(VERTICAL, 6);
    const ALIGN_CENTER: Int = 3;
    gtk_widget_set_valign(prompt, ALIGN_CENTER);
    pack(prompt, icon(CAMERA_ICON, 24), true);
    let gate_label = gtk_label_new(null_mut());
    language::label(gate_label, OFF);
    pack(prompt, gate_label, true);
    gtk_container_add(gate, prompt);
    pack(frame, gate, true);
    signal!(gate, "clicked", start);
    let guide = guide::Guide::new(frame);
    pack(root, guide.overlay, false);
    let controls = gtk_box_new(VERTICAL, 6);
    let title = gtk_label_new(null_mut());
    language::label(title, "Ready for the call?");
    gtk_label_set_xalign(title, 0.);
    name(title, "mirror-title");
    pack(controls, title, false);
    let note = gtk_label_new(null_mut());
    language::label(note, "Check your camera before a call.");
    gtk_label_set_xalign(note, 0.);
    name(note, "mirror-note");
    let row = gtk_box_new(HORIZONTAL, 4);
    let meeting_title = gtk_label_new(null());
    gtk_label_set_xalign(meeting_title, 0.);
    gtk_label_set_ellipsize(meeting_title, ELLIPSIZE_END);
    const MEETING_TITLE_CHARS: Int = 20;
    gtk_label_set_max_width_chars(meeting_title, MEETING_TITLE_CHARS);
    pack(row, meeting_title, true);
    let (join, join_label) = action("go-next-symbolic", "Join");
    crate::calendar::connect_join(join);
    pack(row, join, false);
    pack(controls, row, false);
    pack(controls, note, false);
    pack(controls, gtk_box_new(VERTICAL, 0), true);
    let selfie = pixel::Controls::new(controls);
    let (reverse, flip_text) = action(FLIP_ICON, MIRRORED);
    signal!(reverse, "clicked", flip);
    let tools = gtk_box_new(HORIZONTAL, 4);
    pack(tools, reverse, true);
    pack(tools, crate::edge_light::button(), true);
    pack(controls, tools, false);
    let (stop_button, _) = action("media-playback-stop-symbolic", "Turn off the camera");
    signal!(stop_button, "clicked", stop);
    pack(controls, stop_button, false);
    pack(root, controls, true);
    instant::connect(root);
    PANEL.set(Box::leak(Box::new(Panel {
        root,
        frame,
        gate,
        gate_label,
        flip_text,
        flip_button: reverse,
        stop: stop_button,
        selfie,
        guide,
        note,
        meeting_title,
        meeting_time: Default::default(),
        join,
        join_label,
        open: Cell::new(false),
        mirrored: Cell::new(true),
        stream: Default::default(),
    })));
    root
}
type Meeting<'a> = (&'a str, String, Option<(&'a str, &'a str)>);
pub(crate) unsafe fn meeting(next: Option<Meeting<'_>>, connected: bool) {
    let Some(p) = panel() else { return };
    let (title, time, join) = next.unwrap_or_else(|| {
        (
            "",
            crate::language::text(if connected {
                "No more meetings today"
            } else {
                "Check yourself before the call"
            })
            .to_owned(),
            None,
        )
    });
    gtk_label_set_text(p.meeting_title, cs(title).as_ptr());
    gtk_widget_set_visible(p.meeting_title, (!title.is_empty()) as Int);
    gtk_label_set_text(p.note, cs(&time).as_ptr());
    p.meeting_time.replace(time);
    if let Some((provider, _)) = join {
        let text = format!("{} {provider}", crate::language::text("Join"));
        gtk_label_set_text(p.join_label, cs(&text).as_ptr());
        crate::info(p.join, &text);
    }
    crate::calendar::set_join_url(p.join, join.map(|(_, url)| url));
    gtk_widget_set_visible(p.join, join.is_some() as Int);
}
pub(crate) unsafe fn update_guide() {
    if let Some(p) = panel() {
        p.guide.render();
    }
}
pub unsafe fn visible(open: bool) {
    if let Some(p) = panel() {
        let skin = crate::media::current_skin();
        let changed = p.selfie.skin.replace(skin) != skin;
        if !open || !p.open.get() || changed {
            reset(p, OFF);
            meeting(None, false);
        }
        p.open.set(open);
        crate::shelf_ui::class(p.root, "pixel-mirror", skin == Skin::Pixel);
        crate::shelf_ui::class(p.root, "painted-mirror", skin == Skin::VanGogh);
        crate::shelf_ui::class(p.root, "instant-mirror", skin == Skin::Cassette);
        p.selfie.show_controls();
        gtk_widget_set_visible(p.root, open as Int);
    }
}

#[link(name = "gdk-3")]
extern "C" {
    fn gdk_display_get_default_seat(display: Obj) -> Obj;
    fn gdk_seat_get_pointer(seat: Obj) -> Obj;
    fn gdk_window_get_device_position(
        window: Obj,
        device: Obj,
        x: *mut Int,
        y: *mut Int,
        mask: *mut UInt,
    ) -> Obj;
}
pub unsafe fn pointer_in_window(widget: Obj) -> bool {
    let window = gtk_widget_get_window(widget);
    let seat = gdk_display_get_default_seat(gtk_widget_get_display(widget));
    if window.is_null() || seat.is_null() {
        return false;
    }
    let pointer = gdk_seat_get_pointer(seat);
    if pointer.is_null() {
        return false;
    }
    let (mut x, mut y) = (-1, -1);
    gdk_window_get_device_position(window, pointer, &mut x, &mut y, null_mut());
    (0..gtk_widget_get_allocated_width(widget)).contains(&x)
        && (0..gtk_widget_get_allocated_height(widget)).contains(&y)
}
