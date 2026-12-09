pub(crate) mod cassette;
pub(crate) mod lyrics;
mod pixel;
mod vangogh;

use crate::language::localized;
use crate::theme::{self, Theme};
use cocoa::base::{id, nil, BOOL, NO, YES};
use cocoa::foundation::{NSAutoreleasePool, NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::Command;
use std::process::{Child, Stdio};
use std::sync::{mpsc, OnceLock};
use std::time::Instant;

const WIDTH: f64 = 350.;
const HEIGHT: f64 = 130.;
const FIELD_START: f64 = 128.;
const TITLE: isize = 1;
const ARTIST: isize = 2;
const ART: isize = 3;
const SEEK: isize = 4;
const PREVIOUS: isize = 5;
const PLAY: isize = 6;
const NEXT: isize = 7;
const EMPTY: isize = 8;
const SHUFFLE: isize = 9;
const REPEAT: isize = 10;
const ELAPSED: isize = 11;
const TOTAL: isize = 12;
const OPEN: isize = 13;
const SOURCE_BADGE: isize = 14;
const BADGE_SIZE: f64 = 26.;
const BADGE_X: f64 = 89.;
const BADGE_Y: f64 = 10.;
const CASSETTE_FACE: isize = 20;
const PIXEL_FACE: isize = 21;
const VG_FACE: isize = 22;
const TIMER: &str = "mediaClock";
const PLAYER_TICK: f64 = 1.;
const STREAM_REVISION: &str = "streamRevision";
const MODE_OFF: usize = 1;
const MODE_ONE: usize = 2;
const MODE_ALL: usize = 3;
const REVISION: &str = "mediaRevision";
const READ_FRAGMENT: usize = 4;
const FILE_PLAYER_NOTIFICATIONS: [&str; 2] = [
    "com.apple.Music.playerInfo",
    "com.spotify.client.PlaybackStateChanged",
];
const PREVIOUS_COMMAND: &str = "5";
const TOGGLE_COMMAND: &str = "2";
const NEXT_COMMAND: &str = "4";
const MICROSECONDS_PER_SECOND: f64 = 1_000_000.;

const SCRIPT: &str = r#"function run(args) {
    const action = args[0], players = ['com.spotify.client','com.apple.Music'];
    let paused;
    for (const name of players) {
        try {
            const app = Application(name);
            if (!app.running()) continue;
            const state = app.playerState(), track = app.currentTrack;
            const item = {title:track.name(),artist:track.artist(),album:track.album(),playing:state==='playing',duration:track.duration()/(name===players[0]?1000:1),elapsedTimeNow:app.playerPosition(),bundleIdentifier:name};
            try {
                item.shuffleMode = (name===players[0] ? app.shuffling() : app.shuffleEnabled()) ? 3 : 1;
                item.repeatMode = name===players[0] ? (app.repeating()?3:1) : ({off:1,one:2,all:3}[app.songRepeat()] || 0);
            } catch (_) {}
            if (!item.title) continue;
            if (!paused || item.playing) paused = [app,item];
            if (item.playing) break;
        } catch (_) {}
    }
    if (!paused) return 'null';
    const [app,item] = paused;
    if (action==='send') {
        if(args[1]==='1' && item.playing) app.pause();
        else if(args[1]==='2') app.playpause();
        else if(args[1]==='4') app.nextTrack();
        else if(args[1]==='5') app.previousTrack();
    } else if(action==='shuffle') {
        if(item.bundleIdentifier===players[0]) app.shuffling=Number(args[1])>1;
        else app.shuffleEnabled=Number(args[1])>1;
    } else if(action==='repeat') {
        if(item.bundleIdentifier===players[0]) app.repeating=Number(args[1])>1;
        else app.songRepeat=({1:'off',2:'one',3:'all'})[args[1]];
    } else if(action==='seek') app.playerPosition = Number(args[1])/1000000;
    return JSON.stringify(item);
}"#;

unsafe fn string(value: &str) -> id {
    let object = NSString::alloc(nil).init_str(value);
    msg_send![object, autorelease]
}

pub(crate) fn command() -> (Command, bool) {
    if let Some(contents) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent()?.parent().map(PathBuf::from))
    {
        let script = contents.join("Resources/mediaremote-adapter.pl");
        let framework = contents.join("Frameworks/MediaRemoteAdapter.framework");
        if script.is_file() && framework.join("MediaRemoteAdapter").is_file() {
            let mut command = Command::new("/usr/bin/perl");
            command.arg(script).arg(framework);
            return (command, true);
        }
    }
    let mut command = Command::new("/usr/bin/osascript");
    command.args(["-l", "JavaScript", "-e", SCRIPT, "--"]);
    (command, false)
}

unsafe fn part(view: id, tag: isize) -> id {
    if (CASSETTE_FACE..=VG_FACE).contains(&tag) {
        return FACES.get()[(tag - CASSETTE_FACE) as usize];
    }
    msg_send![view, viewWithTag:tag]
}

unsafe fn symbol(name: &str, description: &str) -> id {
    msg_send![class!(NSImage), imageWithSystemSymbolName:string(name) accessibilityDescription:string(description)]
}

unsafe fn add(view: id, control: id, tag: isize, x: f64, y: f64, w: f64, h: f64) {
    let _: () = msg_send![control,setTag:tag];
    let _: () = msg_send![control,setFrame:NSRect::new(NSPoint::new(x,y),NSSize::new(w,h))];
    let _: () = msg_send![view,addSubview:control];
}

unsafe fn key(dict: id, key: &str) -> id {
    if dict == nil {
        return nil;
    }
    let value: id = msg_send![dict,objectForKey:string(key)];
    let null: id = msg_send![class!(NSNull), null];
    if value == null {
        nil
    } else {
        value
    }
}

unsafe fn text(dict: id, k: &str) -> id {
    let value = key(dict, k);
    if value == nil {
        return string("");
    }
    let valid: BOOL = msg_send![value,isKindOfClass:class!(NSString)];
    if valid == YES {
        value
    } else {
        string("")
    }
}

unsafe fn number(dict: id, k: &str) -> f64 {
    let value = key(dict, k);
    if value == nil {
        return 0.;
    }
    let valid: BOOL = msg_send![value,isKindOfClass:class!(NSNumber)];
    if valid == YES {
        msg_send![value, doubleValue]
    } else {
        0.
    }
}

#[derive(Default)]
struct Snapshot {
    title: String,
    artist: String,
    album: String,
    youtube_app: bool,
    playing: bool,
    duration: f64,
    position: f64,
    art: id,
    source: String,
    shuffle: usize,
    repeat_mode: usize,
}
impl Drop for Snapshot {
    fn drop(&mut self) {
        unsafe {
            if self.art != nil {
                let _: () = msg_send![self.art, release];
            }
        }
    }
}
thread_local! {
    static COVER:Cell<(id,id)>=const {Cell::new((nil,nil))};
    static LAST:RefCell<(Snapshot,Instant)>=RefCell::new((Snapshot::default(),Instant::now()));
    static FACES:Cell<[id;3]>=const {Cell::new([nil;3])};
    static ACTIVE:Cell<Option<Theme>>=const {Cell::new(None)};
    static WATCHER:RefCell<Option<Child>>=const {RefCell::new(None)};
}
unsafe fn owned_text(dict: id, key: &str) -> String {
    let value = text(dict, key);
    let ptr: *const std::ffi::c_char = msg_send![value, UTF8String];
    if ptr.is_null() {
        String::new()
    } else {
        CStr::from_ptr(ptr).to_string_lossy().into_owned()
    }
}
unsafe fn retained(value: id) -> id {
    if value == nil {
        nil
    } else {
        msg_send![value, retain]
    }
}
unsafe fn snapshot(dict: id) -> Snapshot {
    let encoded = key(dict, "artworkData");
    let (previous, cached) = COVER.get();
    let same: BOOL = if encoded == nil {
        NO
    } else {
        msg_send![encoded,isEqual:previous]
    };
    let art = if same == YES {
        retained(cached)
    } else {
        let mut image = nil;
        if encoded != nil {
            let obj: id = msg_send![class!(NSData), alloc];
            let data: id = msg_send![obj,initWithBase64EncodedString:encoded options:0usize];
            if data != nil {
                let obj: id = msg_send![class!(NSImage), alloc];
                image = msg_send![obj,initWithData:data];
                let _: () = msg_send![data, release];
            }
        }
        COVER.set((retained(encoded), retained(image)));
        for old in [previous, cached] {
            if old != nil {
                let _: () = msg_send![old, release];
            }
        }
        image
    };
    let source = owned_text(dict, "parentApplicationBundleIdentifier");
    let playing = number(dict, "playing") != 0.;
    let duration = number(dict, "duration").max(0.);
    let position = if key(dict, "elapsedTimeNow") != nil {
        number(dict, "elapsedTimeNow")
    } else {
        let timestamp = number(dict, "timestampEpochMicros") / MICROSECONDS_PER_SECOND;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        let elapsed = number(dict, "elapsedTimeMicros") / MICROSECONDS_PER_SECOND;
        elapsed
            + if playing && timestamp > 0. {
                (now - timestamp).max(0.)
                    * if key(dict, "playbackRate") == nil {
                        1.
                    } else {
                        number(dict, "playbackRate")
                    }
            } else {
                0.
            }
    };
    let duration = if duration > 0. {
        duration
    } else {
        number(dict, "durationMicros") / MICROSECONDS_PER_SECOND
    };
    Snapshot {
        title: owned_text(dict, "title"),
        artist: owned_text(dict, "artist"),
        album: owned_text(dict, "album"),
        youtube_app: ["clientDisplayName", "applicationDisplayName"]
            .iter()
            .any(|key| {
                owned_text(dict, key)
                    .to_lowercase()
                    .contains("youtube music")
            }),
        playing,
        duration,
        position: position.max(0.),
        source: if source.is_empty() {
            owned_text(dict, "bundleIdentifier")
        } else {
            source
        },
        art,
        shuffle: number(dict, "shuffleMode") as usize,
        repeat_mode: number(dict, "repeatMode") as usize,
    }
}
fn time_label(seconds: f64) -> String {
    let seconds = seconds.max(0.) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
unsafe fn stop_clock(view: id) {
    let timer = *(*view).get_ivar::<id>(TIMER);
    if timer != nil {
        let _: () = msg_send![timer, invalidate];
        let _: () = msg_send![timer, release];
        (*view).set_ivar(TIMER, nil);
    }
}
extern "C" fn tick(this: &Object, _: Sel, _: id) {
    unsafe {
        let view = this as *const Object as id;
        LAST.with_borrow(|(snap, at)| {
            let pos = (snap.position
                + if snap.playing {
                    at.elapsed().as_secs_f64()
                } else {
                    0.
                })
            .min(snap.duration);
            let _: () = msg_send![part(view,ELAPSED),setStringValue:string(&time_label(pos))];
            let _: () = msg_send![part(view,SEEK),setDoubleValue:pos];
        });
    }
}
unsafe fn update_source_badge(badge: id, source: &str) {
    let cell: id = msg_send![badge, cell];
    let previous: id = msg_send![cell, representedObject];
    let identifier = string(source);
    let same: BOOL = if previous == nil {
        NO
    } else {
        msg_send![previous,isEqualToString:identifier]
    };
    if same == NO {
        let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let url: id = if source.is_empty() {
            nil
        } else {
            msg_send![workspace,URLForApplicationWithBundleIdentifier:identifier]
        };
        let icon: id = if url == nil {
            nil
        } else {
            let path: id = msg_send![url, path];
            msg_send![workspace,iconForFile:path]
        };
        let _: () = msg_send![badge,setImage:icon];
        let _: () = msg_send![cell,setRepresentedObject:identifier];
    }
    let image: id = msg_send![badge, image];
    let _: () = msg_send![badge,setHidden:if image == nil {YES} else {NO}];
}

unsafe fn standard(view: id, s: &Snapshot, beret: bool) {
    let empty = s.title.is_empty();
    update_source_badge(part(view, SOURCE_BADGE), if empty { "" } else { &s.source });
    let timed = !empty && s.duration > 0.;
    for tag in [
        TITLE, ARTIST, ART, PREVIOUS, PLAY, NEXT, OPEN, SHUFFLE, REPEAT, ELAPSED, TOTAL, SEEK,
        EMPTY,
    ] {
        let show = match tag {
            EMPTY => empty && !beret,
            TITLE | ART => !empty || beret,
            SHUFFLE | REPEAT => !empty && s.shuffle > 0 && s.repeat_mode > 0,
            TOTAL | SEEK => timed,
            _ => !empty,
        };
        let _: () = msg_send![part(view,tag),setHidden:if show{NO}else{YES}];
    }
    let title = if empty {
        localized("Chưa phát nhạc", "Nothing playing")
    } else {
        string(&s.title)
    };
    let _: () = msg_send![part(view,TITLE),setStringValue:title];
    let _: () = msg_send![part(view,ARTIST),setStringValue:string(&s.artist)];
    let icon = if s.playing { "pause.fill" } else { "play.fill" };
    let theme = theme::current();
    for (tag, icon, label) in [
        (PLAY, icon, if s.playing { "Pause" } else { "Play" }),
        (PREVIOUS, "backward.fill", "Previous"),
        (NEXT, "forward.fill", "Next"),
        (SHUFFLE, "shuffle", "Shuffle"),
        (
            REPEAT,
            if s.repeat_mode == MODE_ONE {
                "repeat.1"
            } else {
                "repeat"
            },
            "Repeat",
        ),
    ] {
        let btn = part(view, tag);
        let img = if beret {
            crate::tabs::themed_image(theme, icon)
        } else {
            symbol(icon, label)
        };
        let _: () = msg_send![btn,setImage:img];
        let active =
            tag == SHUFFLE && s.shuffle > MODE_OFF || tag == REPEAT && s.repeat_mode > MODE_OFF;
        let tint: id = if active {
            msg_send![class!(NSColor), systemOrangeColor]
        } else {
            msg_send![class!(NSColor), whiteColor]
        };
        let _: () = msg_send![btn,setContentTintColor:tint];
        if tag == PLAY {
            control_hint(
                btn,
                if s.playing {
                    localized("Tạm dừng", "Pause")
                } else {
                    localized("Phát", "Play")
                },
            );
        }
    }
    let cover = part(view, ART);
    let image = if s.art != nil {
        s.art
    } else if beret {
        crate::tabs::themed_image(theme, "music.note")
    } else {
        symbol("music.note", "Artwork")
    };
    let _: () = msg_send![cover,setImage:image];
    let color: id = if beret {
        msg_send![class!(NSColor),colorWithSRGBRed:1_f64 green:0.96_f64 blue:0.86_f64 alpha:1_f64]
    } else {
        msg_send![class!(NSColor), whiteColor]
    };
    let faded: id = msg_send![color,colorWithAlphaComponent:if beret{0.75_f64}else{0.6_f64}];
    let _: () = msg_send![part(view,TITLE),setTextColor:color];
    let _: () = msg_send![part(view,ARTIST),setTextColor:faded];
    let accent: id = if beret {
        msg_send![class!(NSColor),colorWithSRGBRed:0.53_f64 green:0.75_f64 blue:0.93_f64 alpha:1_f64]
    } else {
        crate::wings::music_color()
    };
    let _: () = msg_send![part(view,SEEK),setTrackFillColor:accent];
    let slider = part(view, SEEK);
    let _: () = msg_send![slider,setMaxValue:s.duration.max(1.)];
    let _: () = msg_send![slider,setDoubleValue:s.position.min(s.duration)];
    let elapsed = if timed {
        string(&time_label(s.position))
    } else {
        localized("Trực tiếp", "Live")
    };
    let _: () = msg_send![part(view,ELAPSED),setStringValue:elapsed];
    let _: () = msg_send![part(view,TOTAL),setStringValue:string(&time_label(s.duration))];
    if timed && s.playing {
        let timer: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:PLAYER_TICK target:view selector:sel!(mediaTick:) userInfo:nil repeats:YES];
        let retained: id = msg_send![timer, retain];
        (*view).set_ivar(TIMER, retained);
    }
}
unsafe fn paint(view: id) {
    let hidden: BOOL = msg_send![view, isHiddenOrHasHiddenAncestor];
    if hidden == YES {
        lyrics::update_fullscreen();
        return;
    }
    let showing = LAST.with_borrow(|(s, _)| lyrics::visible(s));
    if showing {
        stop_clock(view);
        if let Some(old) = ACTIVE.take() {
            for (kind, tag) in [
                (Theme::Cassette, CASSETTE_FACE),
                (Theme::Pixel, PIXEL_FACE),
                (Theme::VanGogh, VG_FACE),
            ] {
                if old == kind {
                    stop_face(kind, part(view, tag));
                }
            }
        }
        for tag in (TITLE..=SOURCE_BADGE).chain(CASSETTE_FACE..=VG_FACE) {
            let _: () = msg_send![part(view,tag),setHidden:YES];
        }
        lyrics::resync();
        return;
    }
    let theme = theme::current();
    stop_clock(view);
    let old = ACTIVE.replace(Some(theme));
    let faces = [
        (Theme::Cassette, CASSETTE_FACE),
        (Theme::Pixel, PIXEL_FACE),
        (Theme::VanGogh, VG_FACE),
    ];
    for (kind, tag) in faces {
        let face = part(view, tag);
        if old == Some(kind) && kind != theme {
            stop_face(kind, face);
        }
        let _: () = msg_send![face,setHidden:if kind==theme{NO}else{YES}];
    }
    LAST.with_borrow_mut(|(snap, at)| {
        if snap.playing && snap.duration > 0. {
            snap.position = (snap.position + at.elapsed().as_secs_f64()).min(snap.duration);
        }
        *at = Instant::now();
        if matches!(theme, Theme::Standard | Theme::Beret) {
            standard(view, snap, theme == Theme::Beret);
            return;
        }
        for tag in TITLE..=SOURCE_BADGE {
            let _: () = msg_send![part(view,tag),setHidden:YES];
        }
        match theme {
            Theme::Cassette => cassette::render(part(view, CASSETTE_FACE), snap),
            Theme::Pixel => pixel::render(part(view, PIXEL_FACE), snap),
            Theme::VanGogh => vangogh::render(part(view, VG_FACE), snap),
            _ => (),
        }
    });
}
unsafe fn stop_face(theme: Theme, face: id) {
    match theme {
        Theme::Cassette => cassette::hide(face),
        Theme::Pixel => pixel::hide(face),
        Theme::VanGogh => vangogh::hide(face),
        _ => (),
    }
}
unsafe fn control_hint(button: id, label: id) {
    let _: () = msg_send![button,setAccessibilityLabel:label];
    let _: () = msg_send![button,setToolTip:label];
}

const TRANSPORT_LABELS: [(isize, &str, &str); 6] = [
    (OPEN, "Mở ứng dụng nhạc", "Open player"),
    (PREVIOUS, "Bài trước", "Previous"),
    (PLAY, "Phát hoặc tạm dừng", "Play or pause"),
    (NEXT, "Bài tiếp", "Next"),
    (SHUFFLE, "Trộn bài", "Shuffle"),
    (REPEAT, "Lặp lại", "Repeat"),
];

pub(crate) unsafe fn refresh_language(view: id) {
    let [cassette, pixel, painted] = FACES.get();
    for (tag, vi, en) in TRANSPORT_LABELS {
        let label = localized(vi, en);
        control_hint(part(view, tag), label);
        pixel::hint(pixel, tag, label);
        vangogh::hint(painted, tag, label);
        cassette::hint(cassette, tag, label);
    }
    let _: () = msg_send![part(view,EMPTY),setStringValue:localized("Không có nhạc đang phát","Nothing playing")];
    control_hint(part(view, SEEK), localized("Tua bài hát", "Seek"));
    control_hint(
        part(view, SOURCE_BADGE),
        localized("Mở ứng dụng đang phát", "Open playback source"),
    );
    cassette::refresh_language(cassette);
    vangogh::refresh_language(painted);
    paint(view);
}

pub(crate) unsafe fn refresh_accent(view: id) {
    let _: () = msg_send![part(view,SEEK),setTrackFillColor:crate::wings::music_color()];
}
pub unsafe fn restyle(view: id) {
    if ACTIVE.get().is_some_and(|old| old != theme::current()) {
        paint(view);
    }
}
extern "C" fn render(view: &Object, _: Sel, result: id) {
    unsafe {
        let generation: id = msg_send![result, firstObject];
        let gen: u64 = msg_send![generation, unsignedLongLongValue];
        let stream: usize = msg_send![result, count];
        let expected = if stream == 3 {
            STREAM_REVISION
        } else {
            REVISION
        };
        if *view.get_ivar::<u64>(expected) != gen {
            return;
        }
        let data: id = msg_send![result, lastObject];
        let value: id = msg_send![class!(NSJSONSerialization),JSONObjectWithData:data options:READ_FRAGMENT error:nil];
        let valid: BOOL = if value == nil {
            NO
        } else {
            msg_send![value,isKindOfClass:class!(NSDictionary)]
        };
        if stream == 3 {
            let ptr = view as *const Object as id;
            let request = (*ptr).get_mut_ivar::<u64>(REVISION);
            *request = request.wrapping_add(1);
        }
        let dict: id = if valid != YES {
            nil
        } else if stream == 3 {
            key(value, "payload")
        } else {
            value
        };
        let payload: BOOL = if dict == nil {
            NO
        } else {
            msg_send![dict,isKindOfClass:class!(NSDictionary)]
        };
        let snapshot = snapshot(if payload == YES { dict } else { nil });
        crate::wings::track(!snapshot.title.is_empty(), snapshot.playing, snapshot.art);
        LAST.replace((snapshot, Instant::now()));
        crate::actions::refresh();
        paint(view as *const Object as id);
    }
}
type Action = Option<(&'static str, String)>;
type Job = (usize, u64, Action);

unsafe fn deliver(address: usize, generation: u64, stream: bool, bytes: &[u8]) {
    let pool = NSAutoreleasePool::new(nil);
    let data: id = msg_send![class!(NSData),dataWithBytes:bytes.as_ptr() length:bytes.len()];
    let result: id = msg_send![class!(NSMutableArray), array];
    let version: id = msg_send![class!(NSNumber),numberWithUnsignedLongLong:generation];
    let _: () = msg_send![result,addObject:version];
    if stream {
        let _: () = msg_send![result,addObject:version];
    }
    let _: () = msg_send![result,addObject:data];
    let view = address as id;
    let _: () = msg_send![view,performSelectorOnMainThread:sel!(displaySnapshot:) withObject:result waitUntilDone:NO];
    let _: () = msg_send![pool, drain];
}
unsafe fn update(view: id, action: Action) {
    static QUEUE: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            for (address, generation, action) in receiver {
                if let Some((action, arg)) = action {
                    let (mut proc, _) = command();
                    let _ = proc.args([action, &arg]).output();
                }
                let (mut proc, native) = command();
                proc.arg("get");
                if native {
                    proc.arg("--now");
                }
                if let Ok(out) = proc.output() {
                    if out.status.success() {
                        deliver(address, generation, false, &out.stdout);
                    }
                }
            }
        });
        sender
    });
    let revision = (*view).get_mut_ivar::<u64>(REVISION);
    *revision = revision.wrapping_add(1);
    let _ = queue.send((view as usize, *revision, action));
}
unsafe fn watch(view: id) {
    if WATCHER.with_borrow_mut(|child| {
        child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }) {
        return;
    }
    let (mut proc, native) = command();
    if !native {
        return;
    }
    let Ok(mut child) = proc
        .args(["stream", "--micros", "--no-diff", "--debounce=100"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    let stdout = child.stdout.take().unwrap();
    WATCHER.replace(Some(child));
    let revision = (*view).get_mut_ivar::<u64>(STREAM_REVISION);
    *revision = revision.wrapping_add(1);
    let generation = *revision;
    let address = view as usize;
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.split(b'\n').map_while(Result::ok) {
            if !line.is_empty() {
                deliver(address, generation, true, &line);
            }
        }
    });
}
pub unsafe fn hide(view: id) {
    lyrics::hide();
    stop_clock(view);
    if let Some(theme) = ACTIVE.take() {
        for (kind, tag) in [
            (Theme::Cassette, CASSETTE_FACE),
            (Theme::Pixel, PIXEL_FACE),
            (Theme::VanGogh, VG_FACE),
        ] {
            if theme == kind {
                stop_face(kind, part(view, tag));
            }
        }
    }
}
unsafe fn end_watch(view: id) {
    for key in [REVISION, STREAM_REVISION] {
        let revision = (*view).get_mut_ivar::<u64>(key);
        *revision = revision.wrapping_add(1);
    }
    if let Some(mut child) = WATCHER.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

unsafe fn seek_to(view: id, seconds: f64) {
    if seconds.is_finite() && seconds >= 0. {
        update(
            view,
            Some((
                "seek",
                ((seconds * MICROSECONDS_PER_SECOND) as u64).to_string(),
            )),
        );
    }
}
unsafe fn open_player(_: id) {
    LAST.with_borrow(|(snap,_)|{
        if snap.source.is_empty(){return;}
        let apps:id=msg_send![class!(NSRunningApplication),runningApplicationsWithBundleIdentifier:string(&snap.source)];
        let app:id=msg_send![apps,firstObject];
        if app!=nil {let _:BOOL=msg_send![app,activateWithOptions:2_usize];}
        else{
            let workspace:id=msg_send![class!(NSWorkspace),sharedWorkspace];
            let url:id=msg_send![workspace,URLForApplicationWithBundleIdentifier:string(&snap.source)];
            if url!=nil{let _:BOOL=msg_send![workspace,openURL:url];}
        }
    });
}
unsafe fn transport(view: id, tag: isize) {
    let action = match tag {
        PREVIOUS => ("send", PREVIOUS_COMMAND.to_owned()),
        PLAY => ("send", TOGGLE_COMMAND.to_owned()),
        NEXT => ("send", NEXT_COMMAND.to_owned()),
        SHUFFLE => (
            "shuffle",
            LAST.with_borrow(|(s, _)| {
                if s.shuffle > MODE_OFF {
                    MODE_OFF
                } else {
                    MODE_ALL
                }
            })
            .to_string(),
        ),
        REPEAT => (
            "repeat",
            LAST.with_borrow(|(s, _)| match s.repeat_mode {
                MODE_OFF => MODE_ALL,
                MODE_ALL if s.source != "com.spotify.client" => MODE_ONE,
                _ => MODE_OFF,
            })
            .to_string(),
        ),
        _ => return,
    };
    update(view, Some(action));
}
extern "C" fn control(view: &Object, _: Sel, sender: id) {
    unsafe {
        let id = view as *const Object as id;
        let tag: isize = msg_send![sender, tag];
        match tag {
            OPEN | SOURCE_BADGE => open_player(id),
            SEEK => seek_to(id, msg_send![sender, doubleValue]),
            _ => transport(id, tag),
        }
    }
}
extern "C" fn application_quit(view: &Object, _: Sel, _: id) {
    unsafe {
        hide(view as *const Object as id);
        end_watch(view as *const Object as id);
    }
}
extern "C" fn player_changed(view: &Object, _: Sel, _: id) {
    unsafe {
        let view = view as *const Object as id;
        if !WATCHER.with_borrow(|p| p.is_some()) {
            refresh(view);
        }
    }
}

pub(crate) unsafe fn action_lyrics_available() -> bool {
    LAST.with_borrow(|(snap, _)| lyrics::action_available(snap))
}
pub unsafe fn refresh(view: id) {
    paint(view);
    watch(view);
    update(view, None)
}

pub unsafe fn make() -> id {
    let name = "RoostRustMediaTab";
    let class = Class::get(name).unwrap_or_else(|| {
        let mut ty = ClassDecl::new(name, class!(NSView)).unwrap();
        lyrics::register(&mut ty);
        ty.add_ivar::<u64>(REVISION);
        ty.add_ivar::<u64>(STREAM_REVISION);
        ty.add_ivar::<id>(TIMER);
        ty.add_method(sel!(mediaTick:), tick as extern "C" fn(&Object, Sel, id));
        ty.add_method(
            sel!(displaySnapshot:),
            render as extern "C" fn(&Object, Sel, id),
        );
        ty.add_method(
            sel!(mediaAction:),
            control as extern "C" fn(&Object, Sel, id),
        );
        ty.add_method(
            sel!(playerWillQuit:),
            application_quit as extern "C" fn(&Object, Sel, id),
        );
        ty.add_method(
            sel!(playerChanged:),
            player_changed as extern "C" fn(&Object, Sel, id),
        );
        ty.register()
    });
    let view: id = msg_send![class, alloc];
    let view: id =
        msg_send![view,initWithFrame:NSRect::new(NSPoint::new(0.,0.),NSSize::new(WIDTH,HEIGHT))];
    for (tag, y, size, alpha) in [
        (TITLE, 89., 17., 1.),
        (ARTIST, 67., 14., 0.6),
        (EMPTY, 53., 13., 0.5),
    ] {
        let label: id = msg_send![class!(NSTextField),labelWithString:string("")];
        let font: id = if tag == TITLE {
            msg_send![class!(NSFont),boldSystemFontOfSize:size]
        } else {
            msg_send![class!(NSFont),systemFontOfSize:size]
        };
        let color: id = msg_send![class!(NSColor),colorWithWhite:1.0f64 alpha:alpha];
        crate::theme::set_font(label, font);
        let _: () = msg_send![label,setTextColor:color];
        let _: () = msg_send![label,setLineBreakMode:4usize];
        let x = if tag == EMPTY { 0. } else { FIELD_START };
        if tag == EMPTY {
            let _: () = msg_send![label,setAlignment:1isize];
        }
        let width = WIDTH
            - x
            - if tag == TITLE {
                crate::tabs::PLAYER_TIMER_WIDTH
            } else {
                0.
            };
        add(view, label, tag, x, y, width, 24.);
    }
    let cover: id =
        msg_send![class!(NSImageView),imageViewWithImage:symbol("music.note","Artwork")];
    let _: () = msg_send![cover,setWantsLayer:YES];
    let layer: id = msg_send![cover, layer];
    let _: () = msg_send![layer,setCornerRadius:18.0f64];
    let _: () = msg_send![layer,setMasksToBounds:YES];
    add(view, cover, ART, 4., 17., 104., 104.);
    let slider = crate::music_accent::seek_slider(view, sel!(mediaAction:));
    let _: () = msg_send![slider,setContinuous:NO];
    add(
        view,
        slider,
        SEEK,
        FIELD_START + 35.,
        43.,
        WIDTH - FIELD_START - 75.,
        18.,
    );
    for (tag, x, icon, name) in [
        (SHUFFLE, 126., "shuffle", "Shuffle"),
        (REPEAT, 308., "repeat", "Repeat"),
        (PREVIOUS, 167., "backward.fill", "Previous"),
        (PLAY, 207., "play.fill", "Play"),
        (NEXT, 254., "forward.fill", "Next"),
    ] {
        let btn: id = msg_send![class!(NSButton),buttonWithImage:symbol(icon,name) target:view action:sel!(mediaAction:)];
        let _: () = msg_send![btn,setBordered:NO];
        let color: id = msg_send![class!(NSColor), whiteColor];
        let _: () = msg_send![btn,setContentTintColor:color];
        add(view, btn, tag, x, 7., 42., 32.);
    }
    for (tag, x, w) in [(ELAPSED, FIELD_START, 41.), (TOTAL, WIDTH - 37., 37.)] {
        let label: id = msg_send![class!(NSTextField),labelWithString:string("")];
        let font: id = msg_send![class!(NSFont),systemFontOfSize:10_f64];
        theme::set_font(label, font);
        add(view, label, tag, x, 44., w, 15.);
    }
    let open: id = msg_send![class!(NSButton),buttonWithTitle:string("") target:view action:sel!(mediaAction:)];
    let _: () = msg_send![open,setBordered:NO];
    add(view, open, OPEN, 4., 17., 104., 104.);
    let badge: id = msg_send![class!(NSButton),buttonWithTitle:string("") target:view action:sel!(mediaAction:)];
    let _: () = msg_send![badge,setBordered:NO];
    let _: () = msg_send![badge,setImageScaling:2usize];
    let _: () = msg_send![badge,setImagePosition:1usize];
    add(
        view,
        badge,
        SOURCE_BADGE,
        BADGE_X,
        BADGE_Y,
        BADGE_SIZE,
        BADGE_SIZE,
    );
    for tag in TITLE..=SOURCE_BADGE {
        let _: () = msg_send![part(view,tag),setHidden:YES];
    }
    let faces = [cassette::make(view), pixel::make(view), vangogh::make(view)];
    FACES.set(faces);
    for face in faces {
        let parent: id = msg_send![face, superview];
        if parent != view {
            let _: () = msg_send![view,addSubview:face];
        }
        let _: () =
            msg_send![face,setFrame:NSRect::new(NSPoint::new(0.,0.),NSSize::new(WIDTH,HEIGHT))];
        let _: () = msg_send![face,setHidden:YES];
    }
    lyrics::install(view);
    refresh_language(view);
    let notifications: id = msg_send![class!(NSDistributedNotificationCenter), defaultCenter];
    let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
    let _: () = msg_send![center,addObserver:view selector:sel!(playerWillQuit:) name:string("NSApplicationWillTerminateNotification") object:nil];
    for notification in FILE_PLAYER_NOTIFICATIONS {
        let _: () = msg_send![notifications,addObserver:view selector:sel!(playerChanged:) name:string(notification) object:nil];
    }
    watch(view);
    update(view, None);
    view
}

#[test]
fn player_snapshots_normalize_adapter_time_and_source() {
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        for (json, duration, position, source) in [
            (
                r#"{"title":"Demo","duration":127,"elapsedTimeNow":35.25,"bundleIdentifier":"player"}"#,
                127.,
                35.25,
                "player",
            ),
            (
                r#"{"title":"Demo","durationMicros":127000000,"elapsedTimeMicros":35250000,"bundleIdentifier":"helper","parentApplicationBundleIdentifier":"browser"}"#,
                127.,
                35.25,
                "browser",
            ),
        ] {
            let data: id = msg_send![class!(NSData),dataWithBytes:json.as_ptr() length:json.len()];
            let dict: id = msg_send![class!(NSJSONSerialization),JSONObjectWithData:data options:0usize error:nil];
            let snap = snapshot(dict);
            assert_eq!(
                (snap.duration, snap.position, snap.source.as_str()),
                (duration, position, source)
            );
            assert_eq!(time_label(snap.duration), "2:07");
        }
        let _: () = msg_send![pool, drain];
    }
}
