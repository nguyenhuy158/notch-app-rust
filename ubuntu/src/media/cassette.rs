pub(super) mod drawing;
use super::*;
use crate::{cancel, shelf_ui::class};
use std::{f64::consts::TAU, time::Duration};

const TAPE_WIDTH: Int = 259;
const TAPE_HEIGHT: Int = 123;
const DRAG_THRESHOLD: f64 = 6.;
const BURST: Duration = Duration::from_millis(700);
const NORMAL_TURN: f64 = 2.4;
const FAST_TURN: f64 = 0.35;
const FRAME_MS: UInt = 50;
const ALIGN_CENTER: Int = 3;
const ALIGN_START: Int = 1;
const ALIGN_END: Int = 2;
const PRIMARY: UInt = 1;
const BUTTON_AND_MOTION: Int = (1 << 2) | (1 << 8) | (1 << 9);
const BADGE_SIZE: Int = 21;
const KEYS: [(&str, &str); 4] = [
    ("media-skip-backward-symbolic", "Previous"),
    ("media-playback-start-symbolic", "Play"),
    ("media-skip-forward-symbolic", "Next"),
    ("media-eject-symbolic", "Open player"),
];
struct Drag {
    start: f64,
    base: i64,
    source: String,
    id: String,
    moved: bool,
}
pub(super) struct Face {
    pub root: Obj,
    canvas: Obj,
    keys: [Obj; 4],
    modes: [Obj; 2],
    badge: Obj,
    desktop: RefCell<Option<String>>,
    showing: Cell<bool>,
    playing: Cell<bool>,
    drag: RefCell<Option<Drag>>,
    preview: Cell<Option<i64>>,
    burst: Cell<Option<Instant>>,
    angle: Cell<f64>,
    clock: Cell<Instant>,
    timer: Cell<UInt>,
    last_second: Cell<i64>,
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_widget_set_halign(w: Obj, align: Int);
    fn gtk_widget_set_valign(w: Obj, align: Int);
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_widget_queue_draw_area(w: Obj, x: Int, y: Int, width: Int, height: Int);
    fn gtk_overlay_new() -> Obj;
    fn gtk_overlay_add_overlay(w: Obj, c: Obj);
    fn gtk_overlay_set_overlay_pass_through(w: Obj, c: Obj, on: Int);
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_widget_add_events(w: Obj, events: Int);
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_event_get_coords(event: Obj, x: *mut f64, y: *mut f64) -> Int;
    fn gdk_event_get_button(event: Obj, b: *mut UInt) -> Int;
}
fn target(base: i64, dx: f64, width: f64, length: i64) -> i64 {
    if width <= 0. || length <= 0 {
        return base.max(0);
    }
    (base as f64 + dx / width * length as f64 / 2.)
        .round()
        .clamp(0., length as f64) as i64
}
unsafe fn x(event: Obj) -> Option<f64> {
    let (mut x, mut y) = (0., 0.);
    (gdk_event_get_coords(event, &mut x, &mut y) != FALSE).then_some(x)
}
unsafe fn primary(event: Obj) -> bool {
    let mut b = 0;
    gdk_event_get_button(event, &mut b) != FALSE && b == PRIMARY
}
unsafe extern "C" fn press(_: Obj, event: Obj, _: Obj) -> Int {
    let Some(p) = player() else { return FALSE };
    let Some(x) = x(event).filter(|_| primary(event)) else {
        return FALSE;
    };
    let s = p.state.borrow();
    let Some(t) = s.as_ref() else { return FALSE };
    p.cassette.drag.replace(Some(Drag {
        start: x,
        base: estimated(p, t),
        source: t.source.clone(),
        id: t.track_id.clone(),
        moved: false,
    }));
    TRUE
}
unsafe extern "C" fn motion(w: Obj, event: Obj, _: Obj) -> Int {
    let Some(p) = player() else { return FALSE };
    let f = &p.cassette;
    let Some(x) = x(event) else { return FALSE };
    let state = p.state.borrow();
    let Some(t) = state.as_ref() else {
        return FALSE;
    };
    let mut drag = f.drag.borrow_mut();
    let Some(d) = drag.as_mut() else { return FALSE };
    let dx = x - d.start;
    if dx.abs() >= DRAG_THRESHOLD {
        d.moved = true
    }
    if t.seek && d.moved {
        f.preview.set(Some(target(
            d.base,
            dx,
            f64::from(gtk_widget_get_allocated_width(w)),
            t.length,
        )));
        f.animate();
        gtk_widget_queue_draw(w);
    }
    TRUE
}
unsafe extern "C" fn release(w: Obj, e: Obj, _: Obj) -> Int {
    if !primary(e) {
        return FALSE;
    }
    let Some(p) = player() else { return FALSE };
    let f = &p.cassette;
    motion(w, e, null_mut());
    let Some(d) = f.drag.take() else { return FALSE };
    let pos = f.preview.take();
    let state = p.state.borrow();
    if let Some(t) = state
        .as_ref()
        .filter(|t| t.source == d.source && t.track_id == d.id)
    {
        let cmd = if d.moved {
            pos.filter(|_| t.seek).map(Command::Seek)
        } else {
            t.raise.then_some(Command::Raise)
        };
        if let Some(cmd) = cmd {
            send(p, t, cmd);
        }
    }
    f.animate();
    gtk_widget_queue_draw(w);
    TRUE
}
fn send(p: &Player, t: &Track, cmd: Command) {
    let _ = p
        .worker
        .send(Work::Send(t.source.clone(), t.track_id.clone(), cmd));
}
unsafe extern "C" fn action(w: Obj, _: Obj) {
    let Some(p) = player() else { return };
    let f = &p.cassette;
    let s = p.state.borrow();
    let Some(t) = s.as_ref() else { return };
    let cmd = if w == f.keys[0] {
        Command::Previous
    } else if w == f.keys[1] {
        Command::Toggle
    } else if w == f.keys[2] {
        f.burst.set(Some(Instant::now()));
        f.animate();
        Command::Next
    } else if w == f.keys[3] && t.raise {
        Command::Raise
    } else if w == f.modes[0] {
        let Some(on) = t.shuffle else { return };
        Command::Shuffle(!on)
    } else if w == f.modes[1] {
        let Some(mode) = t.repeat else { return };
        Command::Loop(mode.next())
    } else {
        return;
    };
    send(p, t, cmd);
}
unsafe extern "C" fn tick(_: Obj) -> Int {
    let Some(p) = player() else { return FALSE };
    let f = &p.cassette;
    let expired = f.burst.get().is_some_and(|start| start.elapsed() >= BURST);
    if expired {
        f.burst.set(None);
        class(f.keys[2], "pressed", false);
    }
    let fast = f.fast();
    let now = Instant::now();
    let dt = now.duration_since(f.clock.replace(now)).as_secs_f64();
    f.angle
        .set((f.angle.get() + dt * TAU / if fast { FAST_TURN } else { NORMAL_TURN }) % TAU);
    let second = p
        .state
        .borrow()
        .as_ref()
        .map_or(0, |t| estimated(p, t) / (MICRO as i64));
    if f.last_second.replace(second) != second || fast || expired {
        gtk_widget_queue_draw(f.canvas);
    } else {
        let scale = f64::from(gtk_widget_get_allocated_height(f.canvas)) / 150.;
        gtk_widget_queue_draw_area(
            f.canvas,
            (80. * scale) as Int,
            (64. * scale) as Int,
            (156. * scale).ceil() as Int,
            (34. * scale).ceil() as Int,
        );
    }
    if !f.showing.get() || (!f.playing.get() && !fast) {
        f.timer.set(0);
        return FALSE;
    }
    TRUE
}
impl Face {
    pub unsafe fn make() -> Self {
        let root = gtk_box_new(HORIZONTAL, 8);
        name(root, "cassette-player");
        gtk_widget_set_halign(root, ALIGN_CENTER);
        gtk_widget_set_valign(root, ALIGN_CENTER);
        let overlay = gtk_overlay_new();
        let canvas = gtk_drawing_area_new();
        gtk_widget_set_size_request(canvas, TAPE_WIDTH, TAPE_HEIGHT);
        gtk_widget_add_events(canvas, BUTTON_AND_MOTION);
        language::tooltip(canvas, "Cassette tape");
        signal!(canvas, "draw", drawing::draw);
        signal!(canvas, "button-press-event", press);
        signal!(canvas, "motion-notify-event", motion);
        signal!(canvas, "button-release-event", release);
        gtk_container_add(overlay, canvas);
        let badge = crate::icon(LOGO, BADGE_SIZE);
        gtk_widget_set_halign(badge, ALIGN_END);
        gtk_widget_set_valign(badge, ALIGN_START);
        gtk_overlay_add_overlay(overlay, badge);
        gtk_overlay_set_overlay_pass_through(overlay, badge, TRUE);
        pack(root, overlay, false);
        let keys_box = gtk_box_new(VERTICAL, 3);
        gtk_widget_set_valign(keys_box, ALIGN_CENTER);
        pack(root, keys_box, false);
        let key = |row: Obj, sym: &str, label: &'static str| {
            let w = button(sym, label);
            pack(row, w, false);
            signal!(w, "clicked", action);
            w
        };
        let keys = KEYS.map(|(sym, label)| key(keys_box, sym, label));
        let tools = gtk_box_new(VERTICAL, 4);
        gtk_widget_set_valign(tools, ALIGN_CENTER);
        pack(root, tools, false);
        let modes = [
            key(tools, "media-playlist-shuffle-symbolic", "Shuffle"),
            key(tools, "media-playlist-repeat-symbolic", "Repeat"),
        ];
        pack(tools, super::sleep::button(), false);
        for w in modes {
            class(w, "mode", true);
        }
        Self {
            root,
            canvas,
            keys,
            modes,
            badge,
            desktop: RefCell::default(),
            showing: Cell::new(false),
            playing: Cell::new(false),
            drag: RefCell::default(),
            preview: Cell::new(None),
            burst: Cell::new(None),
            angle: Cell::new(0.),
            clock: Cell::new(Instant::now()),
            timer: Cell::new(0),
            last_second: Cell::new(-1),
        }
    }
    pub fn dragging(&self) -> bool {
        self.drag.borrow().is_some()
    }
    fn fast(&self) -> bool {
        self.preview.get().is_some() || self.burst.get().is_some_and(|t| t.elapsed() < BURST)
    }
    unsafe fn animate(&self) {
        let spin = self.showing.get() && (self.playing.get() || self.fast());
        class(self.keys[2], "pressed", self.burst.get().is_some());
        if spin && self.timer.get() == 0 {
            self.clock.set(Instant::now());
            self.timer.set(g_timeout_add(FRAME_MS, tick, null_mut()));
        } else if !spin {
            cancel(&self.timer);
        }
    }
    pub unsafe fn display(&self, on: bool, p: &Player) {
        gtk_widget_set_visible(self.root, on as Int);
        if self.showing.replace(on) != on {
            self.drag.take();
            self.preview.set(None);
            self.burst.set(None);
            if on {
                self.update(p.state.borrow().as_ref(), p)
            } else {
                self.animate()
            }
        }
    }
    pub unsafe fn redraw(&self) {
        gtk_widget_queue_draw(self.canvas);
    }
    pub unsafe fn update(&self, track: Option<&Track>, _: &Player) {
        if !self.showing.get() {
            return;
        }
        if self
            .drag
            .borrow()
            .as_ref()
            .is_some_and(|d| !track.is_some_and(|t| t.track_id == d.id && t.source == d.source))
        {
            self.drag.take();
            self.preview.set(None);
        }
        let empty = Track::default();
        let t = track.unwrap_or(&empty);
        self.playing.set(t.playing);
        self.animate();
        for (&w, on) in self
            .keys
            .iter()
            .zip([t.previous, t.toggle, t.next, t.raise])
        {
            gtk_widget_set_sensitive(w, on as Int);
        }
        class(self.keys[1], "pressed", t.playing);
        gtk_image_set_from_icon_name(
            gtk_button_get_image(self.keys[1]),
            cs(if t.playing {
                "media-playback-pause-symbolic"
            } else {
                "media-playback-start-symbolic"
            })
            .as_ptr(),
            GTK_ICON_BUTTON,
        );
        language::tooltip(self.keys[1], if t.playing { "Pause" } else { "Play" });
        for &w in &self.modes {
            gtk_widget_set_visible(w, t.shuffle.zip(t.repeat).is_some() as Int);
        }
        class(self.modes[0], "pressed", t.shuffle == Some(true));
        class(
            self.modes[1],
            "pressed",
            t.repeat.is_some_and(|m| m != Repeat::Off),
        );
        language::tooltip(
            self.modes[0],
            if t.shuffle == Some(true) {
                "Shuffle on"
            } else {
                "Shuffle off"
            },
        );
        language::tooltip(
            self.modes[1],
            match t.repeat {
                Some(Repeat::All) => "Repeat all",
                Some(Repeat::One) => "Repeat one",
                _ => "Repeat off",
            },
        );
        if self.desktop.borrow().as_deref() != Some(&t.desktop) {
            set_source_badge(self.badge, &t.desktop, BADGE_SIZE);
            self.desktop.replace(Some(t.desktop.clone()));
        }
        language::tooltip(
            self.canvas,
            if t.seek {
                "Click to open the player · drag sideways to seek"
            } else if t.raise {
                "Open player"
            } else {
                "Cassette tape"
            },
        );
        gtk_widget_queue_draw(self.canvas);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dragging_one_tape_width_seeks_half_the_track_and_clamps() {
        assert_eq!(target(100, 260., 260., 400), 300);
        assert_eq!(target(100, -1000., 260., 400), 0);
        assert_eq!(target(100, 1000., 260., 400), 400);
    }
}
