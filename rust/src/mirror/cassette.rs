use super::*;
use crate::theme::{current, Theme};
use objc::runtime::Protocol;

const OUTPUT: &str = "instantPhotoOutput";
const NOTE: &str = "instantMeetingPaper";
pub(super) const TITLE_TAG: isize = 43;
const PAPER: &str = "instantPhotoPaper";
const PHASE: &str = "instantPhotoPhase";
const REVISION: &str = "instantPhotoRevision";
const USER_FLIP: &str = "instantPhotoFlip";
const OWNER: &str = "instantPhotoOwner";
const CONSUMED: &str = "instantPhotoProcessed";
const SNAP: isize = 41;
const CHROME: isize = 42;
const IDLE: usize = 0;
const NATIVE: usize = 1;
const FRAME: usize = 2;
const PRINTING: usize = 3;
const CAPTURE_WAIT: f64 = 4.;
const FALLBACK_WAIT: f64 = 2.;
const SLIDE: f64 = 0.7;
const DEVELOPMENT: f64 = 2.;
const DEVELOP_DELAY: f64 = 0.5;
const PRINT_DONE: f64 = 2.6;
const FADE: f64 = 0.35;
const SHELL: [f64; 3] = [0.93, 0.9, 0.83];
const LEATHER: [f64; 3] = [0.36, 0.25, 0.18];
const BAND: [f64; 3] = [0.91, 0.44, 0.22];
const AMBER: [f64; 3] = [1., 0.78, 0.3];
const INK: [f64; 3] = [0.23, 0.2, 0.17];
const SHADE: [f64; 3] = [0.12, 0.1, 0.14];
const FRAME_COLOR: [f64; 3] = [0.48, 0.42, 0.32];
const STOCK: [f64; 3] = [0.98, 0.97, 0.93];
const STOCK_WIDTH: f64 = 108.;
const STOCK_HEIGHT: f64 = 100.;
const PICTURE_WIDTH: f64 = 96.;
const PICTURE_HEIGHT: f64 = 72.;
const LENS: f64 = 18.;
const H_INSET: f64 = 10.;
const TOP: f64 = 10.;
const BOTTOM: f64 = 36.;
const STRIP: f64 = 26.;
const KEY_H: f64 = 28.;
const PRINT_DEGREES: f64 = 4.;
const EJECT: f64 = 100.;
const BASELINE: f64 = 12.;
const FONT: &str = "AmericanTypewriter-Bold";
const HANDWRITING: &str = "MarkerFelt-Thin";
const DATE_FORMAT: &str = "d/M/yy";
unsafe fn clr(c: [f64; 3], a: f64) -> id {
    msg_send![class!(NSColor),colorWithSRGBRed:c[0] green:c[1] blue:c[2] alpha:a]
}
unsafe fn cg(c: [f64; 3]) -> id {
    msg_send![clr(c, 1.), CGColor]
}
unsafe fn num(x: f64) -> id {
    msg_send![class!(NSNumber),numberWithDouble:x]
}
unsafe fn fill(r: NSRect, c: [f64; 3]) {
    let _: () = msg_send![clr(c, 1.), setFill];
    let _: () = msg_send![class!(NSBezierPath),fillRect:r];
}
unsafe fn ellipse(r: NSRect, c: [f64; 3]) {
    let _: () = msg_send![clr(c, 1.), setFill];
    let p: id = msg_send![class!(NSBezierPath),bezierPathWithOvalInRect:r];
    let _: () = msg_send![p, fill];
}
unsafe fn rounded(r: NSRect, radius: f64) -> id {
    msg_send![class!(NSBezierPath),bezierPathWithRoundedRect:r xRadius:radius yRadius:radius]
}
pub(super) fn finder() -> NSRect {
    rect(
        H_INSET,
        BOTTOM,
        PREVIEW_WIDTH - H_INSET * 2.,
        PREVIEW_HEIGHT - BOTTOM - TOP,
    )
}
extern "C" fn draw(v: &Object, _: Sel, _: NSRect) {
    unsafe {
        let bounds: NSRect = msg_send![v, bounds];
        let outer = rounded(bounds, 12.);
        let hole = rounded(finder(), 6.);
        let frame: id = msg_send![outer, copy];
        let _: () = msg_send![frame,appendBezierPath:hole];
        let _: () = msg_send![frame,setWindingRule:1usize];
        let _: () = msg_send![clr(SHELL, 1.), setFill];
        let _: () = msg_send![frame, fill];
        let _: () = msg_send![frame, release];
        let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
        let _: () = msg_send![outer, addClip];
        fill(rect(0., 0., PREVIEW_WIDTH, STRIP), LEATHER);
        fill(rect(PREVIEW_WIDTH * 0.5 - 60., STRIP, 60., 4.), BAND);
        fill(rect(PREVIEW_WIDTH * 0.5, STRIP, 60., 4.), AMBER);
        ellipse(rect(14., 4., LENS, LENS), [0.6; 3]);
        ellipse(rect(16., 6., LENS - 4., LENS - 4.), [0.12; 3]);
        ellipse(rect(18., 13., 6., 6.), [0.28, 0.38, 0.52]);
        fill(rect(PREVIEW_WIDTH - 36., 8., 22., 10.), [0.85; 3]);
        let style: id = msg_send![class!(NSMutableParagraphStyle), new];
        let _: () = msg_send![style,setAlignment:CENTER];
        let attrs: id = msg_send![class!(NSMutableDictionary), dictionary];
        let mut font: id = msg_send![class!(NSFont),fontWithName:string(FONT) size:9.0f64];
        if font == nil {
            font = msg_send![class!(NSFont),boldSystemFontOfSize:9.0f64];
        }
        let _: () = msg_send![attrs,setObject:style forKey:string("NSParagraphStyle")];
        let _: () = msg_send![attrs,setObject:font forKey:string("NSFont")];
        let _: () = msg_send![attrs,setObject:clr(SHELL,0.8) forKey:string("NSColor")];
        let _: () = msg_send![title("ẢNH LẤY LIỀN","INSTANT"),drawInRect:rect(40.,4.,PREVIEW_WIDTH-80.,14.) withAttributes:attrs];
        let _: () = msg_send![style, release];
        let _: () = msg_send![clr(FRAME_COLOR, 1.), setStroke];
        let _: () = msg_send![outer,setLineWidth:1.5f64];
        let _: () = msg_send![outer, stroke];
        let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
    }
}
extern "C" fn tag(_: &Object, _: Sel) -> isize {
    CHROME
}
extern "C" fn no_hit(_: &Object, _: Sel, _: NSPoint) -> id {
    nil
}
unsafe fn chrome_class() -> &'static Class {
    const NAME: &str = "RoostInstantCameraBody";
    Class::get(NAME).unwrap_or_else(|| {
        let mut c = ClassDecl::new(NAME, class!(NSView)).unwrap();
        c.add_method(sel!(drawRect:), draw as extern "C" fn(&Object, Sel, NSRect));
        c.add_method(sel!(tag), tag as extern "C" fn(&Object, Sel) -> isize);
        c.add_method(
            sel!(hitTest:),
            no_hit as extern "C" fn(&Object, Sel, NSPoint) -> id,
        );
        c.register()
    })
}
unsafe fn generation(view: id) -> u64 {
    *(*view).get_ivar(REVISION)
}
unsafe fn advance(view: id) -> u64 {
    let v = generation(view).wrapping_add(1);
    (*view).set_ivar(REVISION, v);
    v
}
unsafe fn identifier(view: id) -> id {
    msg_send![class!(NSNumber),numberWithUnsignedLongLong:generation(view)]
}
unsafe fn current_request(view: id, n: id) -> bool {
    let seq: u64 = msg_send![n, unsignedLongLongValue];
    seq == generation(view)
}
unsafe fn after(view: id, action: Sel, seconds: f64) {
    let _: () =
        msg_send![view,performSelector:action withObject:identifier(view) afterDelay:seconds];
}
unsafe fn set_phase(v: id, p: usize) {
    (*v).set_ivar(PHASE, p);
    let b = child(v, SNAP);
    let _: () =
        msg_send![b,setEnabled:if p==IDLE && *(*v).get_ivar::<id>(PREVIEW)!=nil{YES}else{NO}];
    let _: () = msg_send![b,setTitle:if p==IDLE{title("● Chụp","● Snap")}else{title("Đang in…","Printing…")}];
}
unsafe fn clear_paper(view: id) {
    let p: id = *(*view).get_ivar(PAPER);
    if p != nil {
        let _: () = msg_send![p, removeFromSuperlayer];
        (*view).set_ivar(PAPER, nil);
    }
}
unsafe fn sub(parent: id, r: NSRect, bg: [f64; 3]) -> id {
    let l: id = msg_send![class!(CALayer), layer];
    let _: () = msg_send![l,setFrame:r];
    let _: () = msg_send![l,setBackgroundColor:cg(bg)];
    let _: () = msg_send![parent,addSublayer:l];
    l
}
unsafe fn animate(layer: id, key: &str, from: id, to: id, time: f64, delay: f64) {
    let key = string(key);
    let a: id = msg_send![class!(CABasicAnimation),animationWithKeyPath:key];
    let _: () = msg_send![a,setFromValue:from];
    let _: () = msg_send![a,setToValue:to];
    let _: () = msg_send![a,setDuration:time];
    let ease: id =
        msg_send![class!(CAMediaTimingFunction),functionWithName:string("easeInEaseOut")];
    let _: () = msg_send![a,setTimingFunction:ease];
    if delay > 0. {
        let t = unsafe { CACurrentMediaTime() };
        let _: () = msg_send![a,setBeginTime:t+delay];
        let _: () = msg_send![a,setFillMode:string("backwards")];
    }
    let _: () = msg_send![layer,addAnimation:a forKey:key];
}
#[link(name = "QuartzCore", kind = "framework")]
extern "C" {
    fn CACurrentMediaTime() -> f64;
}
unsafe fn print_photo(view: id, image: id) {
    clear_paper(view);
    let _: () = msg_send![view,setWantsLayer:YES];
    let root: id = msg_send![view, layer];
    let start = PREVIEW_WIDTH - STOCK_WIDTH * 0.5;
    let end = start + EJECT;
    let y = BASELINE + PREVIEW_HEIGHT * 0.5 - 6.;
    let _: () = msg_send![class!(CATransaction), begin];
    let _: () = msg_send![class!(CATransaction),setDisableActions:YES];
    let paper = sub(
        root,
        rect(
            end - STOCK_WIDTH * 0.5,
            y - STOCK_HEIGHT * 0.5,
            STOCK_WIDTH,
            STOCK_HEIGHT,
        ),
        STOCK,
    );
    (*view).set_ivar(PAPER, paper);
    let _: () = msg_send![paper,setZPosition:100.0f64];
    let _: () = msg_send![paper,setShadowOpacity:0.45f32];
    let _: () = msg_send![paper,setShadowRadius:4.0f64];
    let _: () = msg_send![paper,setShadowOffset:NSSize::new(2.,-3.)];
    let pic = sub(paper, rect(6., 22., PICTURE_WIDTH, PICTURE_HEIGHT), SHADE);
    let _: () = msg_send![pic,setMasksToBounds:YES];
    let _: () = msg_send![pic,setContentsGravity:string("resizeAspectFill")];
    let _: () = msg_send![pic,setContents:image];
    let cover = sub(pic, rect(0., 0., PICTURE_WIDTH, PICTURE_HEIGHT), SHADE);
    let _: () = msg_send![cover,setOpacity:0.0f32];
    let formatter: id = msg_send![class!(NSDateFormatter), new];
    let _: () = msg_send![formatter,setDateFormat:string(DATE_FORMAT)];
    let date: id = msg_send![class!(NSDate), date];
    let caption: id = msg_send![formatter,stringFromDate:date];
    let text: id = msg_send![class!(CATextLayer), layer];
    let _: () = msg_send![text,setString:caption];
    let _: () = msg_send![text,setFont:string(HANDWRITING)];
    let _: () = msg_send![text,setFontSize:11.0f64];
    let _: () = msg_send![text,setFrame:rect(0.,2.,STOCK_WIDTH,17.)];
    let _: () = msg_send![text,setAlignmentMode:string("center")];
    let _: () = msg_send![text,setForegroundColor:cg(INK)];
    let _: () = msg_send![text,setContentsScale:2.0f64];
    let _: () = msg_send![paper,addSublayer:text];
    let _: () = msg_send![formatter, release];
    let rotation = -PRINT_DEGREES.to_radians();
    let _: () = msg_send![paper,setValue:num(rotation) forKeyPath:string("transform.rotation.z")];
    animate(paper, "position.x", num(start), num(end), SLIDE, 0.);
    animate(
        paper,
        "transform.rotation.z",
        num(0.),
        num(rotation),
        SLIDE,
        0.,
    );
    animate(paper, "opacity", num(0.), num(1.), SLIDE * 0.25, 0.);
    animate(
        cover,
        "opacity",
        num(1.),
        num(0.),
        DEVELOPMENT,
        DEVELOP_DELAY,
    );
    let _: () = msg_send![class!(CATransaction), commit];
}
extern "C" fn fade(v: &Object, _: Sel, token: id) {
    unsafe {
        let view = v as *const _ as id;
        if !current_request(view, token) {
            return;
        }
        let p: id = *v.get_ivar(PAPER);
        if p == nil {
            return;
        }
        let _: () = msg_send![p,setOpacity:0.0f32];
        animate(p, "opacity", num(1.), num(0.), FADE, 0.);
        after(view, sel!(finishPrint:), FADE);
    }
}
extern "C" fn finish(v: &Object, _: Sel, n: id) {
    unsafe {
        let view = v as *const _ as id;
        if current_request(view, n) {
            clear_paper(view);
            set_phase(view, IDLE);
        }
    }
}
unsafe fn complete(view: id, rep: id) {
    let flip = *(*view).get_ivar::<BOOL>(USER_FLIP) == YES;
    set_phase(view, PRINTING);
    let hold = |object: id| {
        let owned: id = msg_send![object, retain];
        owned as usize
    };
    let (owner, frame, token, prefix) = (
        hold(view),
        hold(rep),
        hold(identifier(view)),
        hold(title("Ảnh lấy liền", "Instant photo")),
    );
    std::thread::spawn(move || unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let owner = owner as id;
        let frame = frame as id;
        let token = token as id;
        let prefix = prefix as id;
        let bytes = effects::png(frame, false, flip);
        let packet: id = msg_send![class!(NSMutableArray),arrayWithObject:token];
        if bytes != nil {
            let url = effects::write_snapshot(bytes, prefix);
            if url != nil {
                let _: () = msg_send![packet,addObject:url];
                let rep: id = msg_send![class!(NSBitmapImageRep),imageRepWithData:bytes];
                if rep != nil {
                    let _: () = msg_send![packet,addObject:rep];
                }
            }
        }
        let _: () = msg_send![owner,performSelectorOnMainThread:sel!(instantPrintReady:) withObject:packet waitUntilDone:NO];
        for obj in [owner, frame, token, prefix] {
            let _: () = msg_send![obj, release];
        }
        let _: () = msg_send![pool, drain];
    });
}
extern "C" fn print_ready(v: &Object, _: Sel, packet: id) {
    unsafe {
        let view = v as *const _ as id;
        let count: usize = msg_send![packet, count];
        if count > 1 {
            let url: id = msg_send![packet,objectAtIndex:1usize];
            crate::tray::add_url(url);
        }
        if !current_request(view, msg_send![packet, firstObject]) {
            return;
        }
        if count < 3 {
            set_phase(view, IDLE);
            return;
        }
        let rep: id = msg_send![packet, lastObject];
        let image: id = msg_send![rep, CGImage];
        print_photo(view, image);
        after(view, sel!(fadePrint:), PRINT_DONE);
    }
}
unsafe fn fallback(view: id) {
    if effects::request_snapshot(view) {
        set_phase(view, FRAME);
        after(view, sel!(printTimeout:), FALLBACK_WAIT);
    } else {
        set_phase(view, IDLE);
    }
}
pub(super) unsafe fn fallback_frame(view: id, rep: id) {
    if *(*view).get_ivar::<usize>(PHASE) == FRAME {
        complete(view, rep);
    }
}
extern "C" fn timeout(v: &Object, _: Sel, n: id) {
    unsafe {
        let view = v as *const _ as id;
        if !current_request(view, n) {
            return;
        }
        match *v.get_ivar::<usize>(PHASE) {
            NATIVE => fallback(view),
            FRAME => set_phase(view, IDLE),
            _ => (),
        }
    }
}
extern "C" fn processed(d: &Object, _: Sel, _: id, photo: id, error: id) {
    unsafe {
        if error != nil {
            return;
        }
        let data: id = msg_send![photo, fileDataRepresentation];
        if data == nil {
            return;
        }
        let rep: id = msg_send![class!(NSBitmapImageRep),imageRepWithData:data];
        if rep == nil {
            return;
        }
        let _: () = msg_send![d,performSelectorOnMainThread:sel!(instantProcessed:) withObject:rep waitUntilDone:NO];
    }
}
extern "C" fn finished(d: &Object, _: Sel, _: id, _: id, _: id) {
    unsafe {
        let _: () = msg_send![d,performSelectorOnMainThread:sel!(instantFinished:) withObject:nil waitUntilDone:NO];
    }
}
extern "C" fn photo_main(d: &mut Object, _: Sel, rep: id) {
    unsafe {
        let v: id = *d.get_ivar(OWNER);
        if *d.get_ivar::<u64>(REVISION) == generation(v) && *(*v).get_ivar::<usize>(PHASE) == NATIVE
        {
            d.set_ivar(CONSUMED, YES);
            complete(v, rep);
        }
    }
}
extern "C" fn photo_done(d: &Object, _: Sel, _: id) {
    unsafe {
        let v: id = *d.get_ivar(OWNER);
        if *d.get_ivar::<BOOL>(CONSUMED) != YES
            && *d.get_ivar::<u64>(REVISION) == generation(v)
            && *(*v).get_ivar::<usize>(PHASE) == NATIVE
        {
            fallback(v);
        }
        let _: () = msg_send![v, release];
        let _: () = msg_send![d, release];
    }
}
unsafe fn receiver(view: id) -> id {
    const NAME: &str = "RoostInstantPhotoCapture";
    let class = Class::get(NAME).unwrap_or_else(|| {
        let mut t = ClassDecl::new(NAME, class!(NSObject)).unwrap();
        if let Some(protocol) = Protocol::get("AVCapturePhotoCaptureDelegate") {
            t.add_protocol(protocol);
        }
        t.add_ivar::<id>(OWNER);
        t.add_ivar::<u64>(REVISION);
        t.add_ivar::<BOOL>(CONSUMED);
        t.add_method(
            sel!(captureOutput:didFinishProcessingPhoto:error:),
            processed as extern "C" fn(&Object, Sel, id, id, id),
        );
        t.add_method(
            sel!(captureOutput:didFinishCaptureForResolvedSettings:error:),
            finished as extern "C" fn(&Object, Sel, id, id, id),
        );
        t.add_method(
            sel!(instantProcessed:),
            photo_main as extern "C" fn(&mut Object, Sel, id),
        );
        t.add_method(
            sel!(instantFinished:),
            photo_done as extern "C" fn(&Object, Sel, id),
        );
        t.register()
    });
    let d: id = msg_send![class, new];
    let v: id = msg_send![view, retain];
    (*d).set_ivar(OWNER, v);
    (*d).set_ivar(REVISION, generation(view));
    d
}
extern "C" fn snap(v: &Object, _: Sel, _: id) {
    unsafe {
        let view = v as *const _ as id;
        if current() != Theme::Cassette
            || *v.get_ivar::<usize>(PHASE) != IDLE
            || *v.get_ivar::<id>(PREVIEW) == nil
        {
            return;
        }
        advance(view);
        (*view).set_ivar(USER_FLIP, if mirror_enabled() { YES } else { NO });
        let out: id = *v.get_ivar(OUTPUT);
        if out == nil {
            fallback(view);
            return;
        }
        let conn: id = msg_send![out,connectionWithMediaType:AVMediaTypeVideo];
        if conn == nil {
            fallback(view);
            return;
        }
        let on: BOOL = msg_send![conn, isActive];
        if on != YES {
            fallback(view);
            return;
        }
        let support: BOOL = msg_send![conn, isVideoMirroringSupported];
        if support == YES {
            let _: () = msg_send![conn,setAutomaticallyAdjustsVideoMirroring:NO];
            let _: () = msg_send![conn,setVideoMirrored:NO];
        }
        let opts: id = msg_send![class!(AVCapturePhotoSettings), photoSettings];
        if opts == nil {
            fallback(view);
            return;
        }
        set_phase(view, NATIVE);
        let delegate = receiver(view);
        let _: () = msg_send![out,capturePhotoWithSettings:opts delegate:delegate];
        after(view, sel!(printTimeout:), CAPTURE_WAIT);
    }
}
pub(super) unsafe fn stop(view: id) {
    advance(view);
    clear_paper(view);
    set_phase(view, IDLE);
    let output: id = *(*view).get_ivar(OUTPUT);
    if output != nil {
        let s: id = *(*view).get_ivar(SESSION);
        if s != nil {
            let _: () = msg_send![s,removeOutput:output];
        }
        (*view).set_ivar(OUTPUT, nil);
        let _: () = msg_send![output, release];
    }
}
pub(super) unsafe fn meeting(view: id) {
    if current() != Theme::Cassette {
        return;
    }
    let title_field = child(view, TITLE_TAG);
    let line = child(view, MEETING_TITLE);
    let time = child(view, MEETING_TIME);
    let timing: BOOL = msg_send![time, isHidden];
    let row: NSRect = msg_send![line, frame];
    let _: () = msg_send![line,setFrame:rect(row.origin.x+if row.origin.x<DETAILS_X+5.{5.}else{0.},if timing==YES{93.}else{105.},if row.origin.x<DETAILS_X+5.{row.size.width-5.}else{row.size.width},row.size.height)];

    for (field, size, fg) in [
        (title_field, 20., SHELL),
        (line, 14., INK),
        (time, 12., LEATHER),
    ] {
        let font: id = msg_send![class!(NSFont),fontWithName:string(HANDWRITING) size:size];
        if font != nil {
            let _: () = msg_send![field,setFont:font];
        }
        let _: () = msg_send![field,setTextColor:clr(fg,1.)];
    }
}
unsafe fn restore(view: id) {
    let level = *(*view).get_ivar::<usize>(LIGHT);
    for (tag, glyph) in [
        (
            FLIP,
            "arrow.left.and.right.righttriangle.left.righttriangle.right",
        ),
        (
            LAMP,
            if level == 0 {
                "lightbulb"
            } else {
                "lightbulb.fill"
            },
        ),
    ] {
        let b = child(view, tag);
        let _: () = msg_send![b,setImage:symbol(glyph)];
        let _: () = msg_send![b,setContentTintColor:clr([1.;3],1.)];
        background(b, 0.12, 14.);
        let l: id = msg_send![b, layer];
        let _: () = msg_send![l,setBorderWidth:0.0f64];
    }
    apply_flip(view);
    let heading = child(view, TITLE_TAG);
    let font: id = msg_send![class!(NSFont),boldSystemFontOfSize:15.0f64];
    crate::theme::set_font(heading, font);
    let _: () = msg_send![heading,setTextColor:clr([1.;3],1.)];
    let line = child(view, MEETING_TITLE);
    let time = child(view, MEETING_TIME);
    let hidden: BOOL = msg_send![time, isHidden];
    let row: NSRect = msg_send![line, frame];
    let _: () = msg_send![line,setFrame:if hidden==YES{rect(DETAILS_X,107.,DETAILS_WIDTH,24.)}else{rect(row.origin.x,112.,row.size.width,row.size.height)}];

    for (b, n, a) in [
        (line, 12., if hidden == YES { 0.55 } else { 1. }),
        (time, 11., 0.55),
    ] {
        let f: id = msg_send![class!(NSFont),systemFontOfSize:n];
        crate::theme::set_font(b, f);
        let _: () = msg_send![b,setTextColor:clr([1.;3],a)];
    }
}
pub(super) unsafe fn refresh(view: id) {
    let cassette = current() == Theme::Cassette;
    let body = child(view, CHROME);
    let snap = child(view, SNAP);
    let before: BOOL = msg_send![body, isHidden];
    let note: id = *(*view).get_ivar(NOTE);
    let _: () = msg_send![note,setHidden:if cassette{NO}else{YES}];
    let _: () = msg_send![body,setHidden:if cassette{NO}else{YES}];
    let _: () = msg_send![snap,setHidden:if cassette{NO}else{YES}];
    let preview: id = *(*view).get_ivar(PREVIEW);
    if preview != nil {
        let _: () = msg_send![preview,setFrame:if cassette{finder()}else{rect(0.,0.,PREVIEW_WIDTH,PREVIEW_HEIGHT)}];
    }
    if !cassette {
        if before == NO {
            restore(view);
        }
        stop(view);
        return;
    }
    let session: id = *(*view).get_ivar(SESSION);
    if preview != nil && session != nil && *(*view).get_ivar::<id>(OUTPUT) == nil {
        let out: id = msg_send![class!(AVCapturePhotoOutput), new];
        let ok: BOOL = msg_send![session,canAddOutput:out];
        if ok == YES {
            (*view).set_ivar(OUTPUT, out);
            let _: () = msg_send![session,addOutput:out];
        } else {
            let _: () = msg_send![out, release];
        }
    }
    meeting(view);
    let phase = *(*view).get_ivar::<usize>(PHASE);
    set_phase(view, phase);
    for (tag, x, w) in [
        (SNAP, DETAILS_X, 72.),
        (FLIP, DETAILS_X + 76., 76.),
        (LAMP, DETAILS_X + 156., 80.),
    ] {
        let b = child(view, tag);
        let _: () = msg_send![b,setFrame:rect(x,22.,w,KEY_H)];
        let _: () = msg_send![b,setImage:nil];
        let layer: id = msg_send![b, layer];
        let _: () = msg_send![layer,setBackgroundColor:cg(SHELL)];
        let _: () = msg_send![layer,setCornerRadius:4.0f64];
        let _: () = msg_send![layer,setBorderColor:cg(FRAME_COLOR)];
        let _: () = msg_send![layer,setBorderWidth:1.0f64];
        let _: () = msg_send![b,setContentTintColor:clr(INK,1.)];
    }
    let _: () = msg_send![child(view,FLIP),setTitle:if mirror_enabled(){title("⇄ Gương","⇄ Mirror")}else{title("⇄ Thật","⇄ True")}];
}
pub(super) unsafe fn register(t: &mut ClassDecl) {
    for k in [OUTPUT, PAPER, NOTE] {
        t.add_ivar::<id>(k);
    }
    t.add_ivar::<u64>(REVISION);
    t.add_ivar::<usize>(PHASE);
    t.add_ivar::<BOOL>(USER_FLIP);
    t.add_method(
        sel!(instantPrintReady:),
        print_ready as extern "C" fn(&Object, Sel, id),
    );
    t.add_method(sel!(snapInstant:), snap as extern "C" fn(&Object, Sel, id));
    t.add_method(sel!(fadePrint:), fade as extern "C" fn(&Object, Sel, id));
    t.add_method(
        sel!(finishPrint:),
        finish as extern "C" fn(&Object, Sel, id),
    );
    t.add_method(
        sel!(printTimeout:),
        timeout as extern "C" fn(&Object, Sel, id),
    );
}
pub(super) unsafe fn setup(view: id) {
    let body: id = msg_send![chrome_class(), alloc];
    let body: id = msg_send![body,initWithFrame:rect(0.,BASELINE,PREVIEW_WIDTH,PREVIEW_HEIGHT)];
    let _: () = msg_send![view,addSubview:body];
    let _: () = msg_send![body,setWantsLayer:YES];
    let _: () = msg_send![body, release];
    let snap = button(
        view,
        view,
        SNAP,
        string(""),
        "camera",
        sel!(snapInstant:),
        rect(DETAILS_X, 22., 72., KEY_H),
    );
    background(snap, 0.14, 4.);
    let _: () = msg_send![view,setWantsLayer:YES];
    let root: id = msg_send![view, layer];
    let note = sub(
        root,
        rect(DETAILS_X - 3., 85., DETAILS_WIDTH + 4., 45.),
        [0.96, 0.91, 0.75],
    );
    let _: () = msg_send![note,setZPosition:-1.0f64];
    let _: () = msg_send![note,setCornerRadius:1.5f64];
    let _: () = msg_send![note,setValue:num((-2_f64).to_radians()) forKeyPath:string("transform.rotation.z")];
    (*view).set_ivar(NOTE, note);
    let _: () = msg_send![body,setHidden:YES];
    refresh(view);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;
    #[test]
    fn instant_exports_use_new_png_files_in_the_supplied_directory() {
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let uuid: id = msg_send![class!(NSUUID), UUID];
            let name: id = msg_send![uuid, UUIDString];
            let utf8: *const std::ffi::c_char = msg_send![name, UTF8String];
            let root = std::env::temp_dir().join(format!(
                "roost-instant-{}",
                CStr::from_ptr(utf8).to_string_lossy()
            ));
            let root_url: id = msg_send![class!(NSURL),fileURLWithPath:string(root.to_str().unwrap()) isDirectory:YES];
            let tint: id = msg_send![class!(CIColor),colorWithRed:0.3f64 green:0.5f64 blue:0.8f64];
            let input: id = msg_send![class!(CIImage),imageWithColor:tint];
            let ci: id = msg_send![input,imageByCroppingToRect:rect(0.,0.,40.,24.)];
            let bitmap = effects::convert(ci);
            let data = effects::png(bitmap, false, true);
            let _: () = msg_send![bitmap, release];
            for _ in 0..2 {
                assert_ne!(
                    effects::write_snapshot_in(root_url, data, string("Instant photo")),
                    nil
                );
            }
            let folder = root.join("Roost");
            let files: Vec<_> = std::fs::read_dir(&folder)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            assert_eq!(files.len(), 2);
            for p in files {
                let raw = std::fs::read(&p).unwrap();
                assert!(raw.starts_with(b"\x89PNG\r\n\x1a\n"));
                std::fs::remove_file(p).unwrap();
            }
            std::fs::remove_dir(folder).unwrap();
            std::fs::remove_dir(root).unwrap();
            let _: () = msg_send![pool, drain];
        }
    }
}
