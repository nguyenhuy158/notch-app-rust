use cocoa::base::{id, nil, BOOL, NO, YES};
use cocoa::foundation::{NSAutoreleasePool, NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::path::PathBuf;
use std::process::Command;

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
            const item = {title:track.name(),artist:track.artist(),playing:state==='playing',duration:track.duration()/(name===players[0]?1000:1),elapsedTimeNow:app.playerPosition(),bundleIdentifier:name};
            if (!item.title) continue;
            if (!paused || item.playing) paused = [app,item];
            if (item.playing) break;
        } catch (_) {}
    }
    if (!paused) return 'null';
    const [app,item] = paused;
    if (action==='send') {
        if(args[1]==='2') app.playpause();
        else if(args[1]==='4') app.nextTrack();
        else if(args[1]==='5') app.previousTrack();
    } else if(action==='seek') app.playerPosition = Number(args[1])/1000000;
    return JSON.stringify(item);
}"#;

unsafe fn string(value: &str) -> id {
    let object = NSString::alloc(nil).init_str(value);
    msg_send![object, autorelease]
}

fn command() -> (Command, bool) {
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
    msg_send![view, viewWithTag:tag]
}

unsafe fn symbol(name: &str, description: &str) -> id {
    msg_send![class!(NSImage), imageWithSystemSymbolName:string(name) accessibilityDescription:string(description)]
}

unsafe fn localized(vi: &str, en: &str) -> id {
    let languages: id = msg_send![class!(NSLocale), preferredLanguages];
    let first: id = msg_send![languages, firstObject];
    let vietnamese: BOOL = msg_send![first,hasPrefix:string("vi")];
    string(if vietnamese == YES { vi } else { en })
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

extern "C" fn render(view: &Object, _: Sel, result: id) {
    unsafe {
        let revision: id = msg_send![result, firstObject];
        let expected: u64 = msg_send![revision, unsignedLongLongValue];
        if *view.get_ivar::<u64>(REVISION) != expected {
            return;
        }
        let data: id = msg_send![result, lastObject];
        let parsed: id = msg_send![class!(NSJSONSerialization),JSONObjectWithData:data options:READ_FRAGMENT error:nil];
        let valid: BOOL = if parsed == nil {
            NO
        } else {
            msg_send![parsed,isKindOfClass:class!(NSDictionary)]
        };
        let dict = if valid == YES { parsed } else { nil };
        let title = text(dict, "title");
        let length: usize = msg_send![title, length];
        let view_id = view as *const Object as id;
        let hidden = if length == 0 { YES } else { NO };
        for tag in TITLE..=NEXT {
            let _: () = msg_send![part(view_id,tag),setHidden:hidden];
        }
        let _: () = msg_send![part(view_id,EMPTY),setHidden:if length==0 {NO} else {YES}];
        if length == 0 {
            return;
        }
        let _: () = msg_send![part(view_id,TITLE),setStringValue:title];
        let _: () = msg_send![part(view_id,ARTIST),setStringValue:text(dict,"artist")];
        let playing = number(dict, "playing") != 0.;
        let icon = if playing { "pause.fill" } else { "play.fill" };
        let _: () =
            msg_send![part(view_id,PLAY),setImage:symbol(icon,if playing {"Pause"} else {"Play"})];
        let duration = number(dict, "duration");
        let slider = part(view_id, SEEK);
        let _: () = msg_send![slider,setMaxValue:duration.max(1.)];
        let _: () = msg_send![slider,setEnabled:if duration>0. {YES} else {NO}];
        let _: () = msg_send![slider,setDoubleValue:number(dict,"elapsedTimeNow").clamp(0.,duration.max(0.))];
        let art = text(dict, "artworkData");
        let bytes: id = msg_send![class!(NSData), alloc];
        let bytes: id = msg_send![bytes,initWithBase64EncodedString:art options:0usize];
        let image: id = msg_send![class!(NSImage), alloc];
        let image: id = if bytes == nil {
            let _: () = msg_send![image, release];
            nil
        } else {
            msg_send![image,initWithData:bytes]
        };
        if bytes != nil {
            let _: () = msg_send![bytes, release];
        }
        let _: () = msg_send![part(view_id,ART),setImage:if image==nil {symbol("music.note","Artwork")} else {image}];
        if image != nil {
            let _: () = msg_send![image, release];
        }
    }
}

unsafe fn update(view: id, action: Option<(&'static str, String)>) {
    let object = &mut *view;
    let revision = object.get_mut_ivar::<u64>(REVISION);
    *revision = revision.wrapping_add(1);
    let generation = *revision;
    let view_ptr: id = msg_send![view, retain];
    let address = view_ptr as usize;
    std::thread::spawn(move || unsafe {
        let pool = NSAutoreleasePool::new(nil);
        if let Some((action, arg)) = action {
            let (mut proc, _) = command();
            let _ = proc.args([action, &arg]).output();
        }
        let (mut proc, native) = command();
        proc.arg("get");
        if native {
            proc.arg("--now");
        }
        let snapshot = proc
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| out.stdout)
            .unwrap_or_default();
        let data: id =
            msg_send![class!(NSData),dataWithBytes:snapshot.as_ptr() length:snapshot.len()];
        let result: id = msg_send![class!(NSMutableArray), array];
        let version: id = msg_send![class!(NSNumber),numberWithUnsignedLongLong:generation];
        let _: () = msg_send![result,addObject:version];
        let _: () = msg_send![result,addObject:data];
        let view = address as id;
        let _: () = msg_send![view,performSelectorOnMainThread:sel!(displaySnapshot:) withObject:result waitUntilDone:YES];
        let _: () = msg_send![view, release];
        let _: () = msg_send![pool, drain];
    });
}

extern "C" fn control(view: &Object, _: Sel, sender: id) {
    unsafe {
        let tag: isize = msg_send![sender, tag];
        let action = match tag {
            PREVIOUS => ("send", PREVIOUS_COMMAND.to_owned()),
            PLAY => ("send", TOGGLE_COMMAND.to_owned()),
            NEXT => ("send", NEXT_COMMAND.to_owned()),
            SEEK => {
                let at: f64 = msg_send![sender, doubleValue];
                ("seek", ((at * MICROSECONDS_PER_SECOND) as u64).to_string())
            }
            _ => return,
        };
        update(view as *const Object as id, Some(action));
    }
}

extern "C" fn player_changed(view: &Object, _: Sel, _: id) {
    unsafe {
        let view = view as *const Object as id;
        let hidden: BOOL = msg_send![view, isHiddenOrHasHiddenAncestor];
        if hidden == NO {
            refresh(view)
        }
    }
}

pub unsafe fn refresh(view: id) {
    update(view, None)
}

pub unsafe fn make() -> id {
    let name = "RoostRustMediaTab";
    let class = Class::get(name).unwrap_or_else(|| {
        let mut ty = ClassDecl::new(name, class!(NSView)).unwrap();
        ty.add_ivar::<u64>(REVISION);
        ty.add_method(
            sel!(displaySnapshot:),
            render as extern "C" fn(&Object, Sel, id),
        );
        ty.add_method(
            sel!(mediaAction:),
            control as extern "C" fn(&Object, Sel, id),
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
        let label: id = msg_send![class!(NSTextField),labelWithString:if tag==EMPTY {localized("Không có nhạc đang phát","Nothing playing")} else {string("")}];
        let font: id = if tag == TITLE {
            msg_send![class!(NSFont),boldSystemFontOfSize:size]
        } else {
            msg_send![class!(NSFont),systemFontOfSize:size]
        };
        let color: id = msg_send![class!(NSColor),colorWithWhite:1.0f64 alpha:alpha];
        let _: () = msg_send![label,setFont:font];
        let _: () = msg_send![label,setTextColor:color];
        let _: () = msg_send![label,setLineBreakMode:4usize];
        let x = if tag == EMPTY { 0. } else { FIELD_START };
        if tag == EMPTY {
            let _: () = msg_send![label,setAlignment:1isize];
        }
        add(view, label, tag, x, y, WIDTH - x, 24.);
    }
    let cover: id =
        msg_send![class!(NSImageView),imageViewWithImage:symbol("music.note","Artwork")];
    let _: () = msg_send![cover,setWantsLayer:YES];
    let layer: id = msg_send![cover, layer];
    let _: () = msg_send![layer,setCornerRadius:18.0f64];
    let _: () = msg_send![layer,setMasksToBounds:YES];
    add(view, cover, ART, 4., 17., 104., 104.);
    let slider: id = msg_send![class!(NSSlider), sliderWithValue:0.0f64 minValue:0.0f64 maxValue:1.0f64 target:view action:sel!(mediaAction:)];
    let _: () = msg_send![slider,setContinuous:NO];
    let _: () = msg_send![slider,setAccessibilityLabel:localized("Tua bài hát","Seek")];
    add(
        view,
        slider,
        SEEK,
        FIELD_START,
        43.,
        WIDTH - FIELD_START,
        18.,
    );
    for (tag, x, icon, name) in [
        (PREVIOUS, 160., "backward.fill", "Previous"),
        (PLAY, 207., "play.fill", "Play"),
        (NEXT, 254., "forward.fill", "Next"),
    ] {
        let btn: id = msg_send![class!(NSButton),buttonWithImage:symbol(icon,name) target:view action:sel!(mediaAction:)];
        let _: () = msg_send![btn,setBordered:NO];
        let color: id = msg_send![class!(NSColor), whiteColor];
        let _: () = msg_send![btn,setContentTintColor:color];
        add(view, btn, tag, x, 7., 42., 32.);
    }
    for tag in TITLE..=NEXT {
        let _: () = msg_send![part(view,tag),setHidden:YES];
    }
    let notifications: id = msg_send![class!(NSDistributedNotificationCenter), defaultCenter];
    for notification in FILE_PLAYER_NOTIFICATIONS {
        let _: () = msg_send![notifications,addObserver:view selector:sel!(playerChanged:) name:string(notification) object:nil];
    }
    view
}
