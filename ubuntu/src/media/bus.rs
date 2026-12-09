use crate::gtk::{cs, g_object_unref, Int, Obj, Str, UInt};
use std::{
    ffi::CStr,
    ptr::{null, null_mut},
};

const SHUFFLE: &str = "Shuffle";
const LOOP: &str = "LoopStatus";
const NONE: &str = "None";
const PLAYLIST: &str = "Playlist";
const TRACK: &str = "Track";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Repeat {
    Off,
    All,
    One,
}
impl Repeat {
    fn parse(mode: &str) -> Option<Self> {
        match mode {
            NONE => Some(Self::Off),
            PLAYLIST => Some(Self::All),
            TRACK => Some(Self::One),
            _ => None,
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
    fn property(self) -> &'static str {
        match self {
            Self::Off => NONE,
            Self::All => PLAYLIST,
            Self::One => TRACK,
        }
    }
}
const SESSION: i32 = 2;
const DAEMON: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
const PREFIX: &str = "org.mpris.MediaPlayer2.";
const BASE: &str = "org.mpris.MediaPlayer2";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const TIMEOUT_MS: Int = 1000;
const NO_AUTO_START: Int = 1;
const MATCH_NAMESPACE: UInt = 1 << 1;

#[derive(Default, Debug)]
pub(super) struct Track {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: String,
    pub track_id: String,
    pub playing: bool,
    pub length: i64,
    pub position: i64,
    pub rate: f64,
    pub previous: bool,
    pub toggle: bool,
    pub next: bool,
    pub seek: bool,
    pub raise: bool,
    pub desktop: String,
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
}
#[derive(Clone, Copy)]
pub(super) enum Command {
    Previous,
    Toggle,
    Next,
    Seek(i64),
    Raise,
    Shuffle(bool),
    Loop(Repeat),
}

type Notice = unsafe extern "C" fn(Obj, Str, Str, Str, Str, Obj, Obj);
#[link(name = "gio-2.0")]
extern "C" {
    fn g_bus_get_sync(kind: Int, cancel: Obj, error: *mut Obj) -> Obj;
    fn g_dbus_connection_call_sync(
        bus: Obj,
        dest: Str,
        path: Str,
        iface: Str,
        method: Str,
        args: Obj,
        replies: Obj,
        flags: Int,
        timeout: Int,
        cancel: Obj,
        error: *mut Obj,
    ) -> Obj;
    fn g_dbus_connection_signal_subscribe(
        bus: Obj,
        sender: Str,
        iface: Str,
        member: Str,
        path: Str,
        arg0: Str,
        flags: UInt,
        cb: Notice,
        user: Obj,
        destroy: Obj,
    ) -> UInt;
    fn g_dbus_connection_signal_unsubscribe(bus: Obj, subscription: UInt);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_variant_new(format: Str, ...) -> Obj;
    fn g_variant_unref(value: Obj);
    fn g_variant_n_children(value: Obj) -> usize;
    fn g_variant_get_child_value(value: Obj, index: usize) -> Obj;
    fn g_variant_lookup_value(value: Obj, key: Str, ty: Str) -> Obj;
    fn g_variant_get_string(value: Obj, len: *mut usize) -> Str;
    fn g_variant_get_int64(value: Obj) -> i64;
    fn g_variant_get_double(value: Obj) -> f64;
    fn g_variant_get_boolean(value: Obj) -> Int;
    fn g_variant_get_variant(value: Obj) -> Obj;
}
struct Value(Obj);
impl Drop for Value {
    fn drop(&mut self) {
        unsafe { g_variant_unref(self.0) }
    }
}
impl Value {
    fn from(p: Obj) -> Option<Self> {
        if p.is_null() {
            None
        } else {
            Some(Self(p))
        }
    }
    unsafe fn child(&self, i: usize) -> Option<Self> {
        if i < g_variant_n_children(self.0) {
            Self::from(g_variant_get_child_value(self.0, i))
        } else {
            None
        }
    }
    unsafe fn field(&self, key: &str, ty: &str) -> Option<Self> {
        Self::from(g_variant_lookup_value(
            self.0,
            cs(key).as_ptr(),
            cs(ty).as_ptr(),
        ))
    }
    unsafe fn text(&self) -> String {
        let p = g_variant_get_string(self.0, null_mut());
        if p.is_null() {
            String::new()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
    unsafe fn strings(&self) -> Vec<String> {
        (0..g_variant_n_children(self.0))
            .filter_map(|i| self.child(i).map(|v| v.text()))
            .collect()
    }
    unsafe fn string_field(&self, key: &str, ty: &str) -> String {
        self.field(key, ty).map(|v| v.text()).unwrap_or_default()
    }
    unsafe fn boolean(&self, key: &str) -> bool {
        self.field(key, "b")
            .is_some_and(|v| g_variant_get_boolean(v.0) != 0)
    }
}
struct Bus(Obj);
impl Drop for Bus {
    fn drop(&mut self) {
        unsafe { g_object_unref(self.0) }
    }
}
impl Bus {
    unsafe fn open() -> Option<Self> {
        let p = g_bus_get_sync(SESSION, null_mut(), null_mut());
        if p.is_null() {
            None
        } else {
            Some(Self(p))
        }
    }
    unsafe fn call(
        &self,
        dest: &str,
        path: &str,
        iface: &str,
        method: &str,
        args: Obj,
    ) -> Option<Value> {
        Value::from(g_dbus_connection_call_sync(
            self.0,
            cs(dest).as_ptr(),
            cs(path).as_ptr(),
            cs(iface).as_ptr(),
            cs(method).as_ptr(),
            args,
            null_mut(),
            NO_AUTO_START,
            TIMEOUT_MS,
            null_mut(),
            null_mut(),
        ))
    }
    unsafe fn track(&self, name: &str) -> Option<Track> {
        let args = g_variant_new(cs("(s)").as_ptr(), cs(PLAYER).as_ptr());
        let props = self.call(name, PATH, PROPS, "GetAll", args)?.child(0)?;
        let meta = props.field("Metadata", "a{sv}")?;
        let status = props.string_field("PlaybackStatus", "s");
        if status == "Stopped" {
            return None;
        }
        let playing = status == "Playing";
        let control = props.boolean("CanControl");
        let length = meta
            .field("mpris:length", "x")
            .map_or(0, |v| g_variant_get_int64(v.0))
            .max(0);
        let position = props
            .field("Position", "x")
            .or_else(|| {
                let query = g_variant_new(
                    cs("(ss)").as_ptr(),
                    cs(PLAYER).as_ptr(),
                    cs("Position").as_ptr(),
                );
                self.call(name, PATH, PROPS, "Get", query)?
                    .child(0)
                    .and_then(|v| Value::from(g_variant_get_variant(v.0)))
            })
            .map_or(0, |v| g_variant_get_int64(v.0))
            .max(0);
        let track_id = meta.string_field("mpris:trackid", "o");
        let seek = control && props.boolean("CanSeek") && length > 0 && !track_id.is_empty();
        let application = self
            .call(
                name,
                PATH,
                PROPS,
                "GetAll",
                g_variant_new(cs("(s)").as_ptr(), cs(BASE).as_ptr()),
            )
            .and_then(|r| r.child(0));
        let raise = application.as_ref().is_some_and(|v| v.boolean("CanRaise"));
        let desktop = application
            .as_ref()
            .map(|v| v.string_field("DesktopEntry", "s"))
            .unwrap_or_default();
        Some(Track {
            raise,
            desktop,
            source: name.to_owned(),
            album: meta.string_field("xesam:album", "s"),
            title: meta.string_field("xesam:title", "s"),
            artist: meta
                .field("xesam:artist", "as")
                .map(|v| v.strings().join(", "))
                .unwrap_or_default(),
            art: meta.string_field("mpris:artUrl", "s"),
            track_id,
            playing,
            length,
            position,
            rate: props
                .field("Rate", "d")
                .map_or(1., |v| g_variant_get_double(v.0)),
            previous: control && props.boolean("CanGoPrevious"),
            next: control && props.boolean("CanGoNext"),
            toggle: control && props.boolean(if playing { "CanPause" } else { "CanPlay" }),
            seek,
            shuffle: props
                .field(SHUFFLE, "b")
                .filter(|_| control)
                .map(|v| g_variant_get_boolean(v.0) != 0),
            repeat: Repeat::parse(&props.string_field(LOOP, "s")).filter(|_| control),
        })
    }
}
fn playback_order(names: &mut Vec<String>, preferred: &str) {
    names.retain(|name| name.starts_with(PREFIX));
    names.sort_by(|a, b| (a != preferred, a).cmp(&(b != preferred, b)));
}
pub(super) fn read(preferred: &str) -> Option<Track> {
    unsafe {
        let bus = Bus::open()?;
        let mut names = bus
            .call(DAEMON, BUS_PATH, DAEMON, "ListNames", null_mut())?
            .child(0)?
            .strings();
        playback_order(&mut names, preferred);
        let mut fallback = None;
        for name in names {
            if let Some(track) = bus.track(&name) {
                if track.playing {
                    return Some(track);
                }
                if fallback.is_none() {
                    fallback = Some(track);
                }
            }
        }
        fallback
    }
}
pub(super) fn send(source: &str, track_id: &str, command: Command) {
    unsafe {
        let Some(bus) = Bus::open() else {
            return;
        };
        let set_property = |key: &str, value: Obj| {
            (
                PROPS,
                "Set",
                g_variant_new(
                    cs("(ssv)").as_ptr(),
                    cs(PLAYER).as_ptr(),
                    cs(key).as_ptr(),
                    value,
                ),
            )
        };
        let (interface, method, args) = match command {
            Command::Raise => (BASE, "Raise", null_mut()),
            Command::Previous => (PLAYER, "Previous", null_mut()),
            Command::Toggle => (PLAYER, "PlayPause", null_mut()),
            Command::Next => (PLAYER, "Next", null_mut()),
            Command::Seek(us) if !track_id.is_empty() => (
                PLAYER,
                "SetPosition",
                g_variant_new(cs("(ox)").as_ptr(), cs(track_id).as_ptr(), us),
            ),
            Command::Seek(_) => return,
            Command::Shuffle(on) => {
                set_property(SHUFFLE, g_variant_new(cs("b").as_ptr(), Int::from(on)))
            }
            Command::Loop(mode) => set_property(
                LOOP,
                g_variant_new(cs("s").as_ptr(), cs(mode.property()).as_ptr()),
            ),
        };
        bus.call(source, PATH, interface, method, args);
    }
}
const VOLUME: &str = "Volume";
pub(super) fn owner(source: &str) -> Option<String> {
    unsafe {
        let bus = Bus::open()?;
        let args = g_variant_new(cs("(s)").as_ptr(), cs(source).as_ptr());
        Some(
            bus.call(DAEMON, BUS_PATH, DAEMON, "GetNameOwner", args)?
                .child(0)?
                .text(),
        )
    }
}
pub(super) fn volume(source: &str) -> Option<f64> {
    unsafe {
        let bus = Bus::open()?;
        let args = g_variant_new(
            cs("(ss)").as_ptr(),
            cs(PLAYER).as_ptr(),
            cs(VOLUME).as_ptr(),
        );
        let variant = bus.call(source, PATH, PROPS, "Get", args)?.child(0)?;
        let value = Value::from(g_variant_get_variant(variant.0))?;
        let level = g_variant_get_double(value.0);
        (level.is_finite() && level >= 0.).then_some(level)
    }
}
pub(super) fn set_volume(source: &str, value: f64) -> bool {
    unsafe {
        let Some(bus) = Bus::open() else { return false };
        let args = g_variant_new(
            cs("(ssv)").as_ptr(),
            cs(PLAYER).as_ptr(),
            cs(VOLUME).as_ptr(),
            g_variant_new(cs("d").as_ptr(), value),
        );
        bus.call(source, PATH, PROPS, "Set", args).is_some()
    }
}
pub(super) fn pause(source: &str) {
    unsafe {
        if let Some(bus) = Bus::open() {
            bus.call(source, PATH, PLAYER, "Pause", null_mut());
        }
    }
}
pub(super) struct Watch {
    bus: Bus,
    subscriptions: [UInt; 3],
}
impl Watch {
    pub(super) unsafe fn new(notice: Notice) -> Option<Self> {
        let bus = Bus::open()?;
        let mut s = [0; 3];
        for (i, (sender, iface, member, path, arg, flags)) in [
            (None, PROPS, "PropertiesChanged", PATH, Some(PLAYER), 0),
            (None, PLAYER, "Seeked", PATH, None, 0),
            (
                Some(DAEMON),
                DAEMON,
                "NameOwnerChanged",
                BUS_PATH,
                Some(BASE),
                MATCH_NAMESPACE,
            ),
        ]
        .iter()
        .enumerate()
        {
            let sender = sender.map(cs);
            let arg = arg.map(cs);
            s[i] = g_dbus_connection_signal_subscribe(
                bus.0,
                sender.as_ref().map_or(null(), |s| s.as_ptr()),
                cs(iface).as_ptr(),
                cs(member).as_ptr(),
                cs(path).as_ptr(),
                arg.as_ref().map_or(null(), |s| s.as_ptr()),
                *flags,
                notice,
                null_mut(),
                null_mut(),
            );
        }
        Some(Self {
            bus,
            subscriptions: s,
        })
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            for &n in &self.subscriptions {
                g_dbus_connection_signal_unsubscribe(self.bus.0, n);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paused_player_keeps_priority_after_pause_or_seek() {
        let current = format!("{PREFIX}Studio");
        let idle = format!("{PREFIX}Browser");
        let mut names = vec![idle.clone(), DAEMON.to_owned(), current.clone()];
        playback_order(&mut names, &current);
        assert_eq!(names, [current, idle]);
    }
}
