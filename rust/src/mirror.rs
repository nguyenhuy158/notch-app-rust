mod cassette;
mod effects;
mod guide;
use crate::calendar::{self, NextMeeting};
use crate::language::localized as title;
use block::ConcreteBlock;
use cocoa::base::{id, nil, BOOL, NO, YES};
use cocoa::foundation::{NSAutoreleasePool, NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {
    static AVMediaTypeVideo: id;
    static AVLayerVideoGravityResizeAspectFill: id;
    static AVCaptureDeviceTypeBuiltInWideAngleCamera: id;
}

const CLASS: &str = "RoostRustCameraMirror";
const SESSION: &str = "captureSession";
const PREVIEW: &str = "previewLayer";
const LIGHT_WINDOW: &str = "edgeWindow";
const LIGHT: &str = "edgeLevel";
const EPOCH: &str = "requestEpoch";
const ACTIVE: &str = "tabVisible";
const WANTED: &str = "captureWanted";
const CANCEL: &str = "cancellation";
const FLIP_KEY: &str = "mirrorFlip";
const HOST: isize = 1;
const GATE: isize = 2;
const FLIP: isize = 3;
const LAMP: isize = 4;
const MEETING_TITLE: isize = 5;
const MEETING_TIME: isize = 6;
const MEETING_JOIN: isize = 7;
const MEETING_STRIPE: isize = 8;
const JOIN_WIDTH: f64 = 76.;
const STRIPE_SPACE: f64 = 10.;
const UNDETERMINED: isize = 0;
const AUTHORIZED: isize = 3;
const CAMERA_PRIVACY: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera";
const WIDTH: f64 = 580.;
const HEIGHT: f64 = 166.;
const PREVIEW_WIDTH: f64 = 300.;
const PREVIEW_HEIGHT: f64 = 150.;
const PREVIEW_RADIUS: f64 = 18.;
const DETAILS_X: f64 = 330.;
const DETAILS_WIDTH: f64 = 236.;
const LIGHT_WIDTHS: [f64; 4] = [0., 40., 80., 130.];
const LEVEL_BELOW_NOTCH: isize = 24;
const BORDERLESS: usize = 0;
const BUFFERED: usize = 2;
const OVERLAY_SPACES: usize = 1 | (1 << 4) | (1 << 6) | (1 << 8);
const IMAGE_ABOVE: usize = 5;
const IMAGE_LEFT: usize = 2;
const CENTER: isize = 1;
const UNSPECIFIED_POSITION: isize = 0;
const INFO_KEY: &str = "NSCameraUsageDescription";

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn string(s: &str) -> id {
    let v = NSString::alloc(nil).init_str(s);
    msg_send![v, autorelease]
}
unsafe fn child(view: id, tag: isize) -> id {
    if tag == HOST {
        let children: id = msg_send![view, subviews];
        msg_send![children, firstObject]
    } else {
        msg_send![view,viewWithTag:tag]
    }
}
unsafe fn attach(parent: id, view: id, tag: isize, frame: NSRect) {
    let _: () = msg_send![view,setFrame:frame];
    if tag != HOST {
        let _: () = msg_send![view,setTag:tag];
    }
    let _: () = msg_send![parent,addSubview:view];
}
unsafe fn background(view: id, opacity: f64, radius: f64) {
    let _: () = msg_send![view,setWantsLayer:YES];
    let layer: id = msg_send![view, layer];
    let color: id = msg_send![class!(NSColor),colorWithWhite:1.0f64 alpha:opacity];
    let cg: id = msg_send![color, CGColor];
    let _: () = msg_send![layer,setBackgroundColor:cg];
    let _: () = msg_send![layer,setCornerRadius:radius];
    let _: () = msg_send![layer,setMasksToBounds:YES];
}
unsafe fn symbol(name: &str) -> id {
    msg_send![class!(NSImage),imageWithSystemSymbolName:string(name) accessibilityDescription:nil]
}
unsafe fn label(view: id, value: id, frame: NSRect, size: f64, bold: bool, alpha: f64) -> id {
    let label: id = msg_send![class!(NSTextField),labelWithString:value];
    let font: id = if bold {
        msg_send![class!(NSFont),boldSystemFontOfSize:size]
    } else {
        msg_send![class!(NSFont),systemFontOfSize:size]
    };
    let color: id = msg_send![class!(NSColor),colorWithWhite:1.0f64 alpha:alpha];
    let _: () = msg_send![label,setTextColor:color];
    crate::theme::set_font(label, font);
    let _: () = msg_send![label,setFrame:frame];
    let _: () = msg_send![view,addSubview:label];
    label
}
unsafe fn button(
    view: id,
    target: id,
    tag: isize,
    value: id,
    icon: &str,
    action: Sel,
    frame: NSRect,
) -> id {
    let button: id = msg_send![class!(NSButton),buttonWithTitle:value image:symbol(icon) target:target action:action];
    let _: () = msg_send![button,setBordered:NO];
    let _: () = msg_send![button,setImagePosition:if tag==GATE { IMAGE_ABOVE } else { IMAGE_LEFT }];
    let tint: id = msg_send![class!(NSColor),colorWithWhite:1.0f64 alpha:0.9f64];
    let _: () = msg_send![button,setContentTintColor:tint];
    let font: id = msg_send![class!(NSFont),systemFontOfSize:12.0f64 weight:0.3f64];
    crate::theme::set_font(button, font);
    attach(view, button, tag, frame);
    button
}

unsafe fn status() -> isize {
    msg_send![class!(AVCaptureDevice),authorizationStatusForMediaType:AVMediaTypeVideo]
}
unsafe fn can_prompt() -> bool {
    let bundle: id = msg_send![class!(NSBundle), mainBundle];
    let value: id = msg_send![bundle,objectForInfoDictionaryKey:string(INFO_KEY)];
    value != nil
}
unsafe fn mirror_enabled() -> bool {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let setting: id = msg_send![defaults,objectForKey:string(FLIP_KEY)];
    if setting == nil {
        return true;
    }
    let on: BOOL = msg_send![defaults,boolForKey:string(FLIP_KEY)];
    on == YES
}
unsafe fn apply_flip(view: id) {
    let on = mirror_enabled();
    effects::present(view);
    let value = if crate::theme::current() == crate::theme::Theme::Cassette {
        if on {
            title("⇄ Gương", "⇄ Mirror")
        } else {
            title("⇄ Thật", "⇄ True")
        }
    } else if on {
        title("Lật: gương", "Flip: mirror")
    } else {
        title("Lật: thật", "Flip: true view")
    };
    let _: () = msg_send![child(view,FLIP),setTitle:value];
    let preview: id = *(*view).get_ivar(PREVIEW);
    if preview != nil {
        let connection: id = msg_send![preview, connection];
        if connection != nil {
            let supported: BOOL = msg_send![connection, isVideoMirroringSupported];
            if supported == YES {
                let _: () = msg_send![connection,setAutomaticallyAdjustsVideoMirroring:NO];
                let _: () = msg_send![connection,setVideoMirrored:if on {YES} else {NO}];
            }
        }
    }
}
extern "C" fn flip(view: &Object, _: Sel, _: id) {
    unsafe {
        let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
        let _: () =
            msg_send![defaults,setBool:if mirror_enabled(){NO}else{YES} forKey:string(FLIP_KEY)];
        apply_flip(view as *const Object as id)
    }
}
unsafe fn show_gate(view: id, value: id, enabled: bool) {
    let gate = child(view, GATE);
    let _: () = msg_send![gate,setTitle:value];
    let _: () = msg_send![gate,setEnabled:if enabled {YES}else{NO}];
    let _: () = msg_send![gate,setHidden:NO];
}
unsafe fn idle(view: id) {
    let denied = !matches!(status(), AUTHORIZED | UNDETERMINED);
    let label = if denied {
        title(
            "Mở Cài đặt để cấp quyền camera",
            "Open Settings to allow camera access",
        )
    } else {
        title("Bật camera để soi gương", "Turn on the camera")
    };
    let _: () = msg_send![child(view,GATE),setImage:symbol(if denied {"camera.badge.ellipsis"}else{"camera.fill"})];
    show_gate(view, label, true)
}

enum Work {
    Start {
        view: usize,
        session: usize,
        epoch: u64,
        cancel: Arc<AtomicBool>,
    },
    Stop(usize),
}
unsafe fn configure(session: id) -> bool {
    let builtin: id = msg_send![class!(AVCaptureDevice), defaultDeviceWithDeviceType:AVCaptureDeviceTypeBuiltInWideAngleCamera mediaType:AVMediaTypeVideo position:UNSPECIFIED_POSITION];
    let device: id = if builtin == nil {
        msg_send![class!(AVCaptureDevice),defaultDeviceWithMediaType:AVMediaTypeVideo]
    } else {
        builtin
    };
    if device == nil {
        return false;
    }
    let input: id = msg_send![class!(AVCaptureDeviceInput),deviceInputWithDevice:device error:nil];
    if input == nil {
        return false;
    }
    let allowed: BOOL = msg_send![session,canAddInput:input];
    if allowed != YES {
        return false;
    }
    let _: () = msg_send![session,addInput:input];
    true
}
fn worker() -> &'static mpsc::Sender<Work> {
    static WORKER: OnceLock<mpsc::Sender<Work>> = OnceLock::new();
    WORKER.get_or_init(||{
        let (tx,rx)=mpsc::channel();
        std::thread::spawn(move||unsafe{
            for job in rx{
                let pool=NSAutoreleasePool::new(nil);
                match job{
                    Work::Stop(session)=>{
                        let session=session as id;
                        let _:()=msg_send![session,stopRunning];let _:()=msg_send![session,release];
                    }
                    Work::Start{view,session,epoch,cancel}=>{
                        let session=session as id;
                        if !cancel.load(Ordering::Acquire) && configure(session) && !cancel.load(Ordering::Acquire){
                            let _:()=msg_send![session,startRunning];
                        }
                        let revision:id=msg_send![class!(NSNumber),numberWithUnsignedLongLong:epoch];
                        let view=view as id;
                        let _:()=msg_send![view,performSelectorOnMainThread:sel!(sessionStarted:) withObject:revision waitUntilDone:NO];
                        let _:()=msg_send![view,release];let _:()=msg_send![session,release];
                    }
                }
                let _:()=msg_send![pool,drain];
            }
        });tx
    })
}
unsafe fn stop(view: id) {
    cassette::stop(view);
    effects::stop(view);
    let state = &mut *view;
    let epoch = *state.get_ivar::<u64>(EPOCH);
    state.set_ivar(EPOCH, epoch.wrapping_add(1));
    state.set_ivar(WANTED, NO);
    let cancel: usize = *state.get_ivar(CANCEL);
    if cancel != 0 {
        let cancellation = Box::from_raw(cancel as *mut Arc<AtomicBool>);
        cancellation.store(true, Ordering::Release);
        state.set_ivar(CANCEL, 0usize);
    }
    let preview: id = *state.get_ivar(PREVIEW);
    if preview != nil {
        let _: () = msg_send![preview, removeFromSuperlayer];
        let _: () = msg_send![preview, release];
        state.set_ivar(PREVIEW, nil);
    }
    let session: id = *state.get_ivar(SESSION);
    if session != nil {
        state.set_ivar(SESSION, nil);
        let _ = worker().send(Work::Stop(session as usize));
    }
}
fn current_request(active: BOOL, wanted: BOOL, actual: u64, reply: u64) -> bool {
    active == YES && wanted == YES && actual == reply
}
unsafe fn current(view: id, reply: id) -> bool {
    let state = &*view;
    let reply: u64 = msg_send![reply, unsignedLongLongValue];
    current_request(
        *state.get_ivar(ACTIVE),
        *state.get_ivar(WANTED),
        *state.get_ivar(EPOCH),
        reply,
    )
}
extern "C" fn session_started(view: &Object, _: Sel, reply: id) {
    unsafe {
        let view = view as *const Object as id;
        if !current(view, reply) {
            return;
        }
        let session: id = *(*view).get_ivar(SESSION);
        let running: BOOL = msg_send![session, isRunning];
        if running == YES {
            let layer: id = msg_send![class!(AVCaptureVideoPreviewLayer), alloc];
            let layer: id = msg_send![layer,initWithSession:session];
            (*view).set_ivar(PREVIEW, layer);
            let host = child(view, HOST);
            let root: id = msg_send![host, layer];
            let bounds: NSRect = msg_send![host, bounds];
            let _: () = msg_send![layer,setFrame:bounds];
            let _: () = msg_send![layer,setVideoGravity:AVLayerVideoGravityResizeAspectFill];
            let _: () = msg_send![root,addSublayer:layer];
            let _: () = msg_send![child(view,GATE),setHidden:YES];
            effects::refresh(view);
            cassette::refresh(view);
            apply_flip(view);
        } else {
            stop(view);
            show_gate(
                view,
                title(
                    "Camera chưa sẵn sàng. Thử lại",
                    "Camera unavailable. Try again",
                ),
                true,
            );
        }
    }
}
extern "C" fn permission_returned(view: &Object, _: Sel, reply: id) {
    unsafe {
        let view = view as *const Object as id;
        if !current(view, reply) {
            return;
        }
        if status() != AUTHORIZED {
            stop(view);
            idle(view);
            return;
        }
        let session: id = msg_send![class!(AVCaptureSession), new];
        (*view).set_ivar(SESSION, session);
        let cancel = Arc::new(AtomicBool::new(false));
        (*view).set_ivar(CANCEL, Box::into_raw(Box::new(cancel.clone())) as usize);
        show_gate(view, title("Đang mở camera…", "Starting camera…"), false);
        let view: id = msg_send![view, retain];
        let session: id = msg_send![session, retain];
        let epoch: u64 = msg_send![reply, unsignedLongLongValue];
        let _ = worker().send(Work::Start {
            view: view as usize,
            session: session as usize,
            epoch,
            cancel,
        });
    }
}
extern "C" fn activate(view: &Object, _: Sel, _: id) {
    unsafe {
        let view = view as *const Object as id;
        if *(*view).get_ivar::<BOOL>(ACTIVE) != YES || *(*view).get_ivar::<BOOL>(WANTED) == YES {
            return;
        }
        let access = status();
        if !matches!(access, AUTHORIZED | UNDETERMINED) {
            let url: id = msg_send![class!(NSURL),URLWithString:string(CAMERA_PRIVACY)];
            let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let _: BOOL = msg_send![workspace,openURL:url];
            return;
        }
        if !can_prompt() {
            show_gate(
                view,
                title(
                    "Mở ứng dụng đã cài để dùng camera",
                    "Open the installed app to use the camera",
                ),
                false,
            );
            return;
        }
        let epoch = (*(*view).get_ivar::<u64>(EPOCH)).wrapping_add(1);
        (*view).set_ivar(EPOCH, epoch);
        (*view).set_ivar(WANTED, YES);
        let revision: id = msg_send![class!(NSNumber),numberWithUnsignedLongLong:epoch];
        if access == AUTHORIZED {
            permission_returned(&*view, sel!(permissionReturned:), revision);
            return;
        }
        show_gate(
            view,
            title("Đang chờ quyền camera…", "Waiting for camera permission…"),
            false,
        );
        let owned_view: id = msg_send![view, retain];
        let revision: id = msg_send![revision, retain];
        let completion=ConcreteBlock::new(move|_:BOOL|{
        let _:()=msg_send![owned_view,performSelectorOnMainThread:sel!(permissionReturned:) withObject:revision waitUntilDone:NO];
        let _:()=msg_send![revision,release];let _:()=msg_send![owned_view,release];
    }).copy();
        let _: () = msg_send![class!(AVCaptureDevice),requestAccessForMediaType:AVMediaTypeVideo completionHandler:&*completion];
    }
}

extern "C" fn cycle_light(view: &Object, _: Sel, _: id) {
    unsafe {
        let view = view as *const Object as id;
        let previous = *(*view).get_ivar::<usize>(LIGHT);
        let level = (previous + 1) % LIGHT_WIDTHS.len();
        set_light(view, level);
    }
}
unsafe fn set_light(view: id, level: usize) {
    (*view).set_ivar(LIGHT, level);
    let button = child(view, LAMP);
    let labels = [
        ("Đèn viền", "Edge light"),
        ("Đèn: Dịu", "Light: Soft"),
        ("Đèn: Vừa", "Light: Medium"),
        ("Đèn: Mạnh", "Light: Strong"),
    ];
    let _: () = msg_send![button,setTitle:title(labels[level].0,labels[level].1)];
    let _: () = msg_send![button,setImage:symbol(if level==0{"lightbulb"}else{"lightbulb.fill"})];
    let previous: id = *(*view).get_ivar(LIGHT_WINDOW);
    if level == 0 {
        if previous != nil {
            let _: () = msg_send![previous,orderOut:nil];
            let _: () = msg_send![previous, release];
            (*view).set_ivar(LIGHT_WINDOW, nil);
        }
        return;
    }
    let panel: id = msg_send![view, window];
    let screen: id = if panel == nil {
        nil
    } else {
        msg_send![panel, screen]
    };
    if screen == nil {
        return;
    }
    let frame: NSRect = msg_send![screen, frame];
    let window = if previous == nil {
        let new: id = msg_send![class!(NSWindow), alloc];
        let new: id =
            msg_send![new,initWithContentRect:frame styleMask:BORDERLESS backing:BUFFERED defer:NO];
        let clear: id = msg_send![class!(NSColor), clearColor];
        let _: () = msg_send![new,setOpaque:NO];
        let _: () = msg_send![new,setBackgroundColor:clear];
        let _: () = msg_send![new,setHasShadow:NO];
        let _: () = msg_send![new,setIgnoresMouseEvents:YES];
        let _: () = msg_send![new,setLevel:LEVEL_BELOW_NOTCH];
        let _: () = msg_send![new,setCollectionBehavior:OVERLAY_SPACES];
        (*view).set_ivar(LIGHT_WINDOW, new);
        new
    } else {
        previous
    };
    let _: () = msg_send![window,setFrame:frame display:YES];
    let content: id = msg_send![window, contentView];
    let _: () = msg_send![content,setWantsLayer:YES];
    let layer: id = msg_send![content, layer];
    let warm: id =
        msg_send![class!(NSColor),colorWithRed:1.0f64 green:0.95f64 blue:0.86f64 alpha:1.0f64];
    let cg: id = msg_send![warm, CGColor];
    let _: () = msg_send![layer,setBorderColor:cg];
    let _: () = msg_send![layer,setBorderWidth:LIGHT_WIDTHS[level]];
    let _: () = msg_send![window, orderFrontRegardless];
}

pub unsafe fn hide(view: id) {
    (*view).set_ivar(ACTIVE, NO);
    stop(view);
}
unsafe fn show_meeting(view: id, meeting: NextMeeting) {
    let line = child(view, MEETING_TITLE);
    let time = child(view, MEETING_TIME);
    let join = child(view, MEETING_JOIN);
    let stripe = child(view, MEETING_STRIPE);
    let cell: id = msg_send![join, cell];
    let _: () = msg_send![join,setHidden:YES];
    let _: () = msg_send![time,setHidden:YES];
    let _: () = msg_send![stripe,setHidden:YES];
    let _: () = msg_send![cell,setRepresentedObject:nil];
    match meeting {
        NextMeeting::Scheduled {
            title: name,
            when,
            join: link,
            color,
        } => {
            let width = DETAILS_WIDTH - STRIPE_SPACE - if link.is_some() { JOIN_WIDTH } else { 0. };
            let _: () = msg_send![line,setFrame:rect(DETAILS_X+STRIPE_SPACE,112.,width,19.)];
            let _: () = msg_send![line,setStringValue:string(&name)];
            let _: () = msg_send![time,setStringValue:string(&when)];
            let _: () = msg_send![time,setHidden:NO];
            let _: () = msg_send![stripe,setHidden:NO];
            let tint: id = if color == nil {
                msg_send![class!(NSColor), systemBlueColor]
            } else {
                color
            };
            let _: () = msg_send![stripe,setBackgroundColor:tint];
            let _: () = msg_send![stripe,setDrawsBackground:YES];
            let font: id = msg_send![class!(NSFont),boldSystemFontOfSize:12.0f64];
            crate::theme::set_font(line, font);
            let tint: id = msg_send![class!(NSColor), whiteColor];
            let _: () = msg_send![line,setTextColor:tint];
            if let Some((provider, url)) = link {
                let _: () = msg_send![cell,setRepresentedObject:url];
                let _: () = msg_send![join,setTitle:string(&provider)];
                let _: () = msg_send![join,setHidden:NO];
            }
        }
        status => {
            let value = match status {
                NextMeeting::NoneToday => {
                    title("Hôm nay không còn cuộc họp nào", "No more meetings today")
                }
                _ => title(
                    "Soi lại trước khi lên hình",
                    "Check yourself before going on camera",
                ),
            };
            let font: id = msg_send![class!(NSFont),systemFontOfSize:12.0f64];
            crate::theme::set_font(line, font);
            let muted: id = msg_send![class!(NSColor),colorWithWhite:1.0f64 alpha:0.55f64];
            let _: () = msg_send![line,setTextColor:muted];
            let _: () = msg_send![line,setFrame:rect(DETAILS_X,107.,DETAILS_WIDTH,24.)];
            let _: () = msg_send![line,setStringValue:value];
        }
    }
}

pub unsafe fn refresh(view: id, calendar: id) {
    (*view).set_ivar(ACTIVE, YES);
    if *(*view).get_ivar::<BOOL>(WANTED) != YES {
        idle(view)
    }
    apply_flip(view);
    effects::refresh(view);
    cassette::refresh(view);
    if status() == AUTHORIZED && *(*view).get_ivar::<BOOL>(WANTED) == NO {
        activate(&*view, sel!(activateCamera:), nil);
    }
    show_meeting(view, calendar::next_meeting(calendar));
    cassette::meeting(view);
}
pub unsafe fn make() -> id {
    let class = Class::get(CLASS).unwrap_or_else(|| {
        let mut t = ClassDecl::new(CLASS, class!(NSView)).unwrap();
        for key in [SESSION, PREVIEW, LIGHT_WINDOW] {
            t.add_ivar::<id>(key)
        }
        t.add_ivar::<usize>(LIGHT);
        t.add_ivar::<usize>(CANCEL);
        t.add_ivar::<u64>(EPOCH);
        t.add_ivar::<BOOL>(ACTIVE);
        t.add_ivar::<BOOL>(WANTED);
        t.add_method(
            sel!(activateCamera:),
            activate as extern "C" fn(&Object, Sel, id),
        );
        t.add_method(
            sel!(permissionReturned:),
            permission_returned as extern "C" fn(&Object, Sel, id),
        );
        t.add_method(
            sel!(sessionStarted:),
            session_started as extern "C" fn(&Object, Sel, id),
        );
        t.add_method(
            sel!(joinMirrorMeeting:),
            calendar::join as extern "C" fn(&Object, Sel, id),
        );
        t.add_method(sel!(flipMirror:), flip as extern "C" fn(&Object, Sel, id));
        t.add_method(
            sel!(cycleLight:),
            cycle_light as extern "C" fn(&Object, Sel, id),
        );
        effects::register(&mut t);
        cassette::register(&mut t);
        guide::register(&mut t);
        t.register()
    });
    let view: id = msg_send![class, alloc];
    let view: id = msg_send![view,initWithFrame:rect(0.,0.,WIDTH,HEIGHT)];
    let host: id = msg_send![class!(NSView), new];
    let frame = rect(0., 0., PREVIEW_WIDTH, PREVIEW_HEIGHT);
    attach(
        view,
        host,
        HOST,
        rect(0., 12., PREVIEW_WIDTH, PREVIEW_HEIGHT),
    );
    background(host, 0.07, PREVIEW_RADIUS);
    let _: () = msg_send![host, release];
    let gate = button(
        host,
        view,
        GATE,
        title("Bật camera để soi gương", "Turn on the camera"),
        "camera.fill",
        sel!(activateCamera:),
        frame,
    );
    let _: () = msg_send![gate,setAlignment:CENTER];
    let heading = label(
        view,
        title("Sẵn sàng họp?", "Ready for the call?"),
        rect(DETAILS_X, 136., DETAILS_WIDTH, 23.),
        15.,
        true,
        1.,
    );
    let _: () = msg_send![heading,setTag:cassette::TITLE_TAG];
    let line = label(
        view,
        string(""),
        rect(DETAILS_X, 107., DETAILS_WIDTH, 24.),
        12.,
        false,
        0.55,
    );
    let _: () = msg_send![line,setTag:MEETING_TITLE];
    let _: () = msg_send![line,setLineBreakMode:4usize];
    let time = label(
        view,
        string(""),
        rect(
            DETAILS_X + STRIPE_SPACE,
            94.,
            DETAILS_WIDTH - STRIPE_SPACE,
            17.,
        ),
        11.,
        false,
        0.55,
    );
    let _: () = msg_send![time,setTag:MEETING_TIME];
    let stripe = label(
        view,
        string(""),
        rect(DETAILS_X, 97., 3., 30.),
        11.,
        false,
        1.,
    );
    let _: () = msg_send![stripe,setTag:MEETING_STRIPE];
    let join = button(
        view,
        view,
        MEETING_JOIN,
        string(""),
        "video.fill",
        sel!(joinMirrorMeeting:),
        rect(
            DETAILS_X + DETAILS_WIDTH - JOIN_WIDTH,
            106.,
            JOIN_WIDTH,
            25.,
        ),
    );
    background(join, 0.14, 12.);
    show_meeting(view, NextMeeting::PermissionRequired);
    let flip = button(
        view,
        view,
        FLIP,
        title("Lật: gương", "Flip: mirror"),
        "arrow.left.and.right.righttriangle.left.righttriangle.right",
        sel!(flipMirror:),
        rect(DETAILS_X, 55., DETAILS_WIDTH, 28.),
    );
    let lamp = button(
        view,
        view,
        LAMP,
        title("Đèn viền", "Edge light"),
        "lightbulb",
        sel!(cycleLight:),
        rect(DETAILS_X, 19., DETAILS_WIDTH, 28.),
    );
    background(flip, 0.12, 14.);
    background(lamp, 0.12, 14.);
    guide::setup(view);
    effects::setup(view);
    cassette::setup(view);
    apply_flip(view);
    view
}

pub unsafe fn restyle(view: id) {
    effects::refresh(view);
    cassette::refresh(view);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permission_reply_requires_the_same_open_camera_request() {
        assert!(current_request(YES, YES, 1, 1));
        assert!(!current_request(NO, NO, 2, 1));
        assert!(!current_request(YES, NO, 2, 1));
        assert!(!current_request(YES, YES, 3, 1));
    }
}
