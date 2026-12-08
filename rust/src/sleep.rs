use crate::{language, media, sound};
use cocoa::base::{id, nil, BOOL, NO};
use cocoa::foundation::{NSAutoreleasePool, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::cell::RefCell;
use std::ffi::CStr;
use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::Once;
use std::time::{SystemTime, UNIX_EPOCH};

const CLASS: &str = "RoostRustSleepTimer";
const PRESETS: [isize; 5] = [15, 30, 45, 60, 90];
const EXTEND: isize = -1;
const CANCEL: isize = -2;
const AFTER_TRACK: isize = -3;
const MINUTE: f64 = 60.;
const FADE_TIME: f64 = 30.;
const TRACK_FADE_TIME: f64 = 6.;
const FADE_TICK: f64 = 0.25;
const PLAYER_EARLY_STOP: f64 = 0.4;
const RESCHEDULE_TOLERANCE: f64 = 1.;
const TOUCH_TOLERANCE: f32 = 0.03;
const MIN_VOLUME: f32 = 0.01;
const RESTORE_DELAY: f64 = 1.2;
const MICRO: f64 = 1_000_000.;
const PAUSE_COMMAND: &str = "1";
const STREAM_ARGS: [&str; 4] = ["stream", "--micros", "--no-artwork", "--no-diff"];
const SNAPSHOT_ARGS: [&str; 2] = ["--now", "--no-artwork"];
const RUN_LOOP_COMMON: &str = "kCFRunLoopCommonModes";
const WAKE_NOTICE: &str = "NSWorkspaceDidWakeNotification";
const QUIT_NOTICE: &str = "NSApplicationWillTerminateNotification";
const PLAYBACK_NOTICES: [&str; 2] = [
    "com.apple.Music.playerInfo",
    "com.spotify.client.PlaybackStateChanged",
];

#[derive(Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Idle,
    Minutes,
    Song(Option<String>),
}
#[derive(Clone, Copy)]
struct Fade {
    device: u32,
    from: f32,
    last: f32,
    start: f64,
    end: f64,
}
impl Fade {
    fn volume(self, now: f64) -> f32 {
        let fraction = ((self.end - now) / (self.end - self.start)).clamp(0., 1.) as f32;
        self.from * fraction * fraction
    }
    fn owns(self, device: u32, volume: Option<f32>) -> bool {
        self.device == device && volume.is_some_and(|v| (v - self.last).abs() <= TOUCH_TOLERANCE)
    }
}
#[derive(Default)]
struct State {
    mode: Mode,
    deadline: Option<f64>,
    fade: Option<Fade>,
    revision: u64,
    query: u64,
    stream: Option<Child>,
    timer: id,
    target: id,
}
thread_local! {
    static STATE:RefCell<State>=RefCell::new(State::default());
}
fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}
unsafe fn ns(value: &str) -> id {
    let string = NSString::alloc(nil).init_str(value);
    msg_send![string, autorelease]
}
unsafe fn as_string(value: id) -> String {
    if value == nil {
        return String::new();
    }
    let is_string: BOOL = msg_send![value,isKindOfClass:class!(NSString)];
    if is_string == NO {
        return String::new();
    }
    let p: *const i8 = msg_send![value, UTF8String];
    if p.is_null() {
        String::new()
    } else {
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

unsafe fn stop_timer(s: &mut State) {
    if s.timer != nil {
        let _: () = msg_send![s.timer, invalidate];
        let _: () = msg_send![s.timer, release];
        s.timer = nil;
    }
}
unsafe fn schedule(s: &mut State, action: Sel, seconds: f64) {
    stop_timer(s);
    let timer: id = msg_send![class!(NSTimer),timerWithTimeInterval:seconds.max(0.) target:s.target selector:action userInfo:nil repeats:NO];
    s.timer = msg_send![timer, retain];
    let runloop: id = msg_send![class!(NSRunLoop), mainRunLoop];
    let _: () = msg_send![runloop,addTimer:timer forMode:ns(RUN_LOOP_COMMON)];
}

fn stop_stream(s: &mut State) {
    if let Some(mut child) = s.stream.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}
fn restore(s: &mut State) {
    if let Some(f) = s.fade.take() {
        let (device, volume, _) = sound::output_state();
        if f.owns(device, volume) {
            sound::set_output_volume(f.device, f.from);
        }
    }
}
unsafe fn reset(s: &mut State) {
    stop_timer(s);
    stop_stream(s);
    restore(s);
    s.mode = Mode::Idle;
    s.deadline = None;
    s.revision = s.revision.wrapping_add(1);
}

#[derive(Clone)]
struct Track {
    title: String,
    playing: bool,
    duration: f64,
    position: f64,
}
unsafe fn field(data: id, k: &str) -> id {
    msg_send![data,objectForKey:ns(k)]
}
unsafe fn number(data: id, k: &str) -> Option<f64> {
    let v = field(data, k);
    if v == nil {
        return None;
    }
    let valid: BOOL = msg_send![v,isKindOfClass:class!(NSNumber)];
    if valid == NO {
        return None;
    }
    let n: f64 = msg_send![v, doubleValue];
    n.is_finite().then_some(n)
}
unsafe fn track(data: id) -> Option<Track> {
    let count: usize = msg_send![data, length];
    if count == 0 {
        return None;
    }
    const READ_FRAGMENTS: usize = 4;
    let object: id = msg_send![class!(NSJSONSerialization),JSONObjectWithData:data options:READ_FRAGMENTS error:nil];
    if object == nil {
        return None;
    }
    let valid: BOOL = msg_send![object,isKindOfClass:class!(NSDictionary)];
    if valid == NO {
        return None;
    }
    let payload = field(object, "payload");
    let item = if payload == nil { object } else { payload };
    let valid: BOOL = msg_send![item,isKindOfClass:class!(NSDictionary)];
    if valid == NO {
        return None;
    }
    let title = as_string(field(item, "title"));
    if title.is_empty() {
        return None;
    }
    let playing = number(item, "playing").unwrap_or(0.) != 0.;
    let duration = number(item, "duration")
        .or_else(|| number(item, "durationMicros").map(|n| n / MICRO))
        .unwrap_or(0.);
    let position = number(item, "elapsedTimeNow").unwrap_or_else(|| {
        let pos = number(item, "elapsedTimeMicros").unwrap_or(0.) / MICRO;
        let rate = if playing {
            number(item, "playbackRate").unwrap_or(1.)
        } else {
            0.
        };
        pos + number(item, "timestampEpochMicros")
            .map_or(0., |ts| (now() - ts / MICRO).max(0.) * rate)
    });
    Some(Track {
        title,
        playing,
        duration,
        position,
    })
}

unsafe fn deliver(target: usize, generation: u64, query: u64, bytes: &[u8]) {
    let pool = NSAutoreleasePool::new(nil);
    let data: id = msg_send![class!(NSData),dataWithBytes:bytes.as_ptr() length:bytes.len()];
    let result: id = msg_send![class!(NSMutableArray), array];
    for n in [generation, query] {
        let n: id = msg_send![class!(NSNumber),numberWithUnsignedLongLong:n];
        let _: () = msg_send![result,addObject:n];
    }
    let _: () = msg_send![result,addObject:data];
    let target = target as id;
    let _: () = msg_send![target,performSelectorOnMainThread:sel!(sleepTrack:) withObject:result waitUntilDone:NO];
    let _: () = msg_send![pool, drain];
}

fn query(s: &mut State) {
    s.query = s.query.wrapping_add(1);
    let (generation, query, target) = (s.revision, s.query, s.target as usize);
    std::thread::spawn(move || {
        let (mut proc, native) = media::command();
        proc.arg("get");
        if native {
            proc.args(SNAPSHOT_ARGS);
        }
        let bytes = proc
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| o.stdout)
            .unwrap_or_default();
        unsafe {
            deliver(target, generation, query, &bytes);
        }
    });
}
fn listen(s: &mut State) -> bool {
    let (mut proc, native) = media::command();
    if !native {
        return false;
    }
    let Ok(mut child) = proc
        .args(STREAM_ARGS)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let Some(out) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return false;
    };
    let (generation, target) = (s.revision, s.target as usize);
    std::thread::spawn(move || {
        let mut reader = BufReader::new(out);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => unsafe { deliver(target, generation, 0, &line) },
            }
        }
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let generation: id = msg_send![class!(NSNumber),numberWithUnsignedLongLong:generation];
            let target = target as id;
            let _: () = msg_send![target,performSelectorOnMainThread:sel!(sleepStreamClosed:) withObject:generation waitUntilDone:NO];
            let _: () = msg_send![pool, drain];
        }
    });
    s.stream = Some(child);
    true
}

fn length(mode: &Mode) -> f64 {
    if matches!(mode, Mode::Song(_)) {
        TRACK_FADE_TIME
    } else {
        FADE_TIME
    }
}

unsafe fn plan(s: &mut State) {
    let Some(end) = s.deadline else {
        stop_timer(s);
        return;
    };
    if let Some(f) = s.fade {
        schedule(s, sel!(sleepTick:), (f.end - now()).min(FADE_TICK));
    } else if end <= now() {
        finish(s);
    } else if end - length(&s.mode) <= now() {
        query(s);
    } else {
        schedule(s, sel!(sleepBegin:), end - length(&s.mode) - now());
    }
}

unsafe fn begin(s: &mut State, playing: bool) {
    let Some(end) = s.deadline else {
        return;
    };
    let time = now();
    if end <= time {
        finish(s);
        return;
    }
    let (device, volume, muted) = sound::output_state();
    if let Some(volume) = volume.filter(|v| playing && !muted && *v > MIN_VOLUME && device != 0) {
        s.fade = Some(Fade {
            device,
            from: volume,
            last: volume,
            start: time,
            end,
        });
        schedule(s, sel!(sleepTick:), (end - time).min(FADE_TICK));
    } else {
        schedule(s, sel!(sleepFinish:), end - time);
    }
}
unsafe fn finish(s: &mut State) {
    if matches!(s.mode, Mode::Idle) {
        return;
    }
    stop_timer(s);
    stop_stream(s);
    s.revision = s.revision.wrapping_add(1);
    s.mode = Mode::Idle;
    s.deadline = None;
    let target = s.target as usize;
    let rev = s.revision;
    std::thread::spawn(move || {
        let (mut proc, _) = media::command();
        let _ = proc.args(["send", PAUSE_COMMAND]).output();
        let pool = NSAutoreleasePool::new(nil);
        let gen: id = msg_send![class!(NSNumber),numberWithUnsignedLongLong:rev];
        let target = target as id;
        let _: () = msg_send![target,performSelectorOnMainThread:sel!(sleepPaused:) withObject:gen waitUntilDone:NO];
        let _: () = msg_send![pool, drain];
    });
    if s.fade.is_some() {
        schedule(s, sel!(sleepRestore:), RESTORE_DELAY + FADE_TIME);
    }
}

#[derive(PartialEq, Debug)]
enum TrackTiming {
    Changed,
    Waiting,
    Ends(f64),
}
fn track_timing(armed: &str, t: &Track, time: f64) -> TrackTiming {
    if t.title != armed {
        TrackTiming::Changed
    } else if !t.playing || t.duration <= 0. {
        TrackTiming::Waiting
    } else {
        TrackTiming::Ends(time + (t.duration - t.position - PLAYER_EARLY_STOP).max(0.))
    }
}

extern "C" fn receive(_: &Object, _: Sel, payload: id) {
    unsafe {
        STATE.with_borrow_mut(|s| {
            let g: id = msg_send![payload, firstObject];
            let generation: u64 = msg_send![g, unsignedLongLongValue];
            let q: id = msg_send![payload,objectAtIndex:1usize];
            let request: u64 = msg_send![q, unsignedLongLongValue];
            if generation != s.revision || (request != 0 && request != s.query) {
                return;
            }
            let Some(t) = track(msg_send![payload, lastObject]) else {
                if matches!(s.mode, Mode::Song(None)) {
                    reset(s);
                } else if s.mode == Mode::Minutes {
                    begin(s, false);
                }
                return;
            };
            if let Mode::Song(armed) = &mut s.mode {
                let armed = armed.get_or_insert_with(|| t.title.clone());
                match track_timing(armed, &t, now()) {
                    TrackTiming::Changed => {
                        finish(s);
                        return;
                    }
                    TrackTiming::Waiting => {
                        restore(s);
                        stop_timer(s);
                        s.deadline = None;
                        return;
                    }
                    TrackTiming::Ends(end) => {
                        if s.fade.is_some() {
                            return;
                        }
                        let unchanged = s
                            .deadline
                            .is_some_and(|prev| (prev - end).abs() < RESCHEDULE_TOLERANCE);
                        if unchanged && request == 0 && s.timer != nil {
                            return;
                        }
                        s.deadline = Some(end);
                        if end - now() > TRACK_FADE_TIME {
                            plan(s);
                            return;
                        }
                    }
                }
            }
            if s.mode != Mode::Idle {
                begin(s, t.playing);
            }
        })
    }
}
extern "C" fn stream_closed(_: &Object, _: Sel, generation: id) {
    unsafe {
        STATE.with_borrow_mut(|s| {
            let g: u64 = msg_send![generation, unsignedLongLongValue];
            if s.revision == g && matches!(s.mode, Mode::Song(_)) {
                stop_stream(s);
                query(s);
            }
        })
    }
}
extern "C" fn timer_begin(_: &Object, _: Sel, _: id) {
    STATE.with_borrow_mut(query);
}
extern "C" fn timer_finish(_: &Object, _: Sel, _: id) {
    unsafe { STATE.with_borrow_mut(|s| finish(s)) }
}
extern "C" fn timer_tick(_: &Object, _: Sel, _: id) {
    unsafe {
        STATE.with_borrow_mut(|s| {
            let Some(mut f) = s.fade else {
                return;
            };
            let (device, volume, _) = sound::output_state();
            if !f.owns(device, volume) {
                s.fade = None;
                reset(s);
                return;
            }
            let time = now();
            let value = f.volume(time);
            if sound::set_output_volume(f.device, value) {
                f.last = sound::output_state().1.unwrap_or(value);
                s.fade = Some(f);
            } else {
                restore(s);
                schedule(s, sel!(sleepFinish:), f.end - time);
                return;
            }
            if time >= f.end {
                finish(s);
            } else {
                schedule(s, sel!(sleepTick:), (f.end - time).min(FADE_TICK));
            }
        })
    }
}
extern "C" fn timer_restore(_: &Object, _: Sel, _: id) {
    unsafe {
        STATE.with_borrow_mut(|s| {
            restore(s);
            stop_timer(s);
        })
    }
}
extern "C" fn paused(_: &Object, _: Sel, generation: id) {
    unsafe {
        STATE.with_borrow_mut(|s| {
            let g: u64 = msg_send![generation, unsignedLongLongValue];
            if s.revision == g && s.fade.is_some() {
                schedule(s, sel!(sleepRestore:), RESTORE_DELAY);
            }
        })
    }
}
extern "C" fn update_track(_: &Object, _: Sel, _: id) {
    STATE.with_borrow_mut(|s| {
        if matches!(s.mode, Mode::Song(_)) && s.stream.is_none() {
            query(s);
        }
    });
}
extern "C" fn wake(_: &Object, _: Sel, _: id) {
    unsafe {
        STATE.with_borrow_mut(|s| match s.mode {
            Mode::Idle => {
                restore(s);
                stop_timer(s);
            }
            Mode::Minutes => plan(s),
            Mode::Song(_) => query(s),
        })
    }
}
extern "C" fn terminate(_: &Object, _: Sel, _: id) {
    unsafe { STATE.with_borrow_mut(|s| reset(s)) }
}

extern "C" fn select(_: &Object, _: Sel, sender: id) {
    unsafe {
        let tag: isize = msg_send![sender, tag];
        STATE.with_borrow_mut(|s| {
            let extend = s.deadline.unwrap_or_else(now).max(now());
            reset(s);
            match tag {
                CANCEL => (),
                AFTER_TRACK => {
                    s.mode = Mode::Song(None);
                    if !listen(s) {
                        query(s);
                    }
                }
                EXTEND => {
                    s.mode = Mode::Minutes;
                    s.deadline = Some(extend + PRESETS[0] as f64 * MINUTE);
                    plan(s);
                }
                n if PRESETS.contains(&n) => {
                    s.mode = Mode::Minutes;
                    s.deadline = Some(now() + n as f64 * MINUTE);
                    plan(s);
                }
                _ => (),
            }
        })
    }
}
unsafe fn item(menu: id, title: id, target: id, tag: isize) {
    let i: id = msg_send![class!(NSMenuItem), alloc];
    let i: id = msg_send![i,initWithTitle:title action:sel!(sleepSelect:) keyEquivalent:ns("")];
    let _: () = msg_send![i,setTarget:target];
    let _: () = msg_send![i,setTag:tag];
    let _: () = msg_send![menu,addItem:i];
    let _: () = msg_send![i, release];
}

extern "C" fn build(_: &Object, _: Sel, m: id) {
    unsafe {
        let _: () = msg_send![m, removeAllItems];
        STATE.with_borrow(|s|{
            let title=match s.mode{
                Mode::Idle=>language::localized("Hẹn giờ tắt nhạc","Sleep timer"),
                Mode::Song(_)=>language::localized("Tắt nhạc khi hết bài này","Stops after this song"),
                Mode::Minutes=>{
                    let date:id=msg_send![class!(NSDate),dateWithTimeIntervalSince1970:s.deadline.unwrap_or_else(now)];
                    let formatter:id=msg_send![class!(NSDateFormatter),new];
                    let _:()=msg_send![formatter,setDateFormat:ns("HH:mm")];
                    let t=as_string(msg_send![formatter,stringFromDate:date]);
                    let _:()=msg_send![formatter,release];
                    language::localized(&format!("Tắt nhạc lúc {t}"),&format!("Music stops at {t}"))
                }
            };
            let header:id=msg_send![class!(NSMenuItem),new];let _:()=msg_send![header,setTitle:title];let _:()=msg_send![header,setEnabled:NO];
            let _:()=msg_send![m,addItem:header];let _:()=msg_send![header,release];
            if s.mode!=Mode::Idle{
                if s.mode==Mode::Minutes{item(m,language::localized("Thêm 15 phút","Add 15 minutes"),s.target,EXTEND);}
                item(m,language::localized("Huỷ hẹn giờ","Cancel timer"),s.target,CANCEL);
            }
            let sep:id=msg_send![class!(NSMenuItem),separatorItem];let _:()=msg_send![m,addItem:sep];
            for n in PRESETS{
                let title=match n{
                    60=>language::localized("1 giờ","1 hour"),90=>language::localized("1 giờ 30","1.5 hours"),
                    _=>language::localized(&format!("{n} phút"),&format!("{n} min")),
                };
                item(m,title,s.target,n);
            }
            item(m,language::localized("Khi hết bài này","After this song"),s.target,AFTER_TRACK);
            if matches!(s.mode,Mode::Song(_)){let last:id=msg_send![m,itemWithTag:AFTER_TRACK];let _:()=msg_send![last,setState:1isize];}
        });
    }
}

pub unsafe fn start() {
    static CLASS_INIT: Once = Once::new();
    CLASS_INIT.call_once(|| {
        let mut decl = ClassDecl::new(CLASS, class!(NSObject)).unwrap();
        for (sel, method) in [
            (
                sel!(menuNeedsUpdate:),
                build as extern "C" fn(&Object, Sel, id),
            ),
            (sel!(sleepSelect:), select),
            (sel!(sleepBegin:), timer_begin),
            (sel!(sleepFinish:), timer_finish),
            (sel!(sleepTick:), timer_tick),
            (sel!(sleepRestore:), timer_restore),
            (sel!(sleepTrack:), receive),
            (sel!(sleepPaused:), paused),
            (sel!(sleepStreamClosed:), stream_closed),
            (sel!(sleepPlayerChanged:), update_track),
            (sel!(sleepWake:), wake),
            (sel!(sleepTerminate:), terminate),
        ] {
            decl.add_method(sel, method);
        }
        decl.register();
    });
    STATE.with_borrow_mut(|s|{
        if s.target!=nil{return;}
        s.target=msg_send![Class::get(CLASS).unwrap(),new];
        let ws:id=msg_send![class!(NSWorkspace),sharedWorkspace];
        let notifications:id=msg_send![ws,notificationCenter];
        let _:()=msg_send![notifications,addObserver:s.target selector:sel!(sleepWake:) name:ns(WAKE_NOTICE) object:nil];
        let center:id=msg_send![class!(NSNotificationCenter),defaultCenter];
        let _:()=msg_send![center,addObserver:s.target selector:sel!(sleepTerminate:) name:ns(QUIT_NOTICE) object:nil];
        let distributed:id=msg_send![class!(NSDistributedNotificationCenter),defaultCenter];
        for name in PLAYBACK_NOTICES{
            let _:()=msg_send![distributed,addObserver:s.target selector:sel!(sleepPlayerChanged:) name:ns(name) object:nil];
        }
    });
}

pub unsafe fn menu() -> id {
    start();
    let m: id = msg_send![class!(NSMenu), new];
    let target = STATE.with_borrow(|s| s.target);
    let _: () = msg_send![m,setDelegate:target];
    let _: () = msg_send![m,setAutoenablesItems:NO];
    build(&*target, sel!(menuNeedsUpdate:), m);
    msg_send![m, autorelease]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fade_is_quadratic_and_relinquishes_changed_output() {
        let f = Fade {
            device: 77,
            from: 0.8,
            last: 0.8,
            start: 10.,
            end: 40.,
        };
        assert_eq!(f.volume(9.), 0.8);
        assert_eq!(f.volume(25.), 0.2);
        assert_eq!(f.volume(41.), 0.);
        assert!(f.owns(77, Some(0.79)));
        assert!(!f.owns(77, Some(0.6)));
        assert!(!f.owns(88, Some(0.8)));
    }
    #[test]
    fn song_timer_tracks_seek_pause_and_song_change() {
        let mut t = Track {
            title: "Fixture".into(),
            duration: 240.,
            position: 120.,
            playing: true,
        };
        assert_eq!(track_timing("Fixture", &t, 10.), TrackTiming::Ends(129.6));
        t.position = 230.;
        assert_eq!(track_timing("Fixture", &t, 10.), TrackTiming::Ends(19.6));
        t.playing = false;
        assert_eq!(track_timing("Fixture", &t, 10.), TrackTiming::Waiting);
        assert_eq!(track_timing("Other", &t, 10.), TrackTiming::Changed);
    }
}
