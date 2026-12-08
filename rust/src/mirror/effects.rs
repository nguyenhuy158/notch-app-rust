use super::*;
use crate::theme::{current, Theme};
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::AtomicU64;
use std::time::{SystemTime, UNIX_EPOCH};

const FRAME_OUTPUT: &str = "mirrorEffectsOutput";
const DELEGATE: &str = "mirrorEffectsDelegate";
const PAINT_LAYER: &str = "mirrorFilteredFrameLayer";
const LAST: &str = "mirrorEffectsLastFrame";
const OWNER: &str = "mirrorEffectsOwner";
const STYLE: &str = "mirrorEffectsStyle";
const STATE: &str = "mirrorEffectsState";
const TOGGLE: isize = 9;
const SAVE: isize = 10;
const FACE: isize = 11;
const PIXEL: usize = 1;
const PAINT: usize = 2;
const FPS_MS: u64 = 125;
const PIXEL_WIDTH: f64 = 112.;
const PAINT_WIDTH: f64 = 960.;
const UPSCALE: f64 = 8.;
const QUALITY: &str = "inputLevels";
const TINT: &str = "CIColorControls";
const SECOND: f64 = 1_000.;
const PNG: usize = 4;
const BGRA: u32 = u32::from_be_bytes(*b"BGRA");
const BUNDLE_QUEUE: &[u8] = b"roost.mirror.effects\0";
const ROI: f64 = 5.;
const TEXTURE: usize = 256;
const SEED: u64 = 0x9E3779B97F4A7C15;
const SHADER: &str = include_str!("kuwahara.cikernel");
const COLOR_DARK: [f64; 3] = [0.08, 0.07, 0.18];
const COLOR_GOLD: [f64; 3] = [1., 0.9, 0.43];
const COLOR_LILAC: [f64; 3] = [0.91, 0.88, 1.];
const COLOR_INK: [f64; 3] = [0.043, 0.078, 0.2];
const COLOR_PAINT: [f64; 3] = [0.949, 0.757, 0.306];
const PHOTOS_DIRECTORY: &str = "Roost";
const PICTURES_DIRECTORY: usize = 19;
const USER_DOMAIN: usize = 1;
const NO_OVERWRITE: usize = 2;
const FLIP_ORIENTATION: i32 = 2;

#[link(name = "CoreImage", kind = "framework")]
extern "C" {
    static kCIFormatL8: i32;
}
#[link(name = "CoreMedia", kind = "framework")]
extern "C" {
    fn CMSampleBufferGetImageBuffer(sample: *const c_void) -> *mut c_void;
}
#[link(name = "CoreVideo", kind = "framework")]
extern "C" {
    static kCVPixelBufferPixelFormatTypeKey: id;
    static kCVPixelBufferWidthKey: id;
    static kCVPixelBufferHeightKey: id;
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGImageRelease(image: id);
    fn CGColorSpaceCreateDeviceGray() -> id;
    fn CGColorSpaceRelease(cs: id);
}
extern "C" {
    fn dispatch_queue_create(label: *const i8, attr: *const c_void) -> *mut c_void;
    fn dispatch_release(q: *mut c_void);
}
thread_local! {static AVATAR:Cell<bool>=const{Cell::new(false)}; static BRUSH:Cell<bool>=const{Cell::new(true)};}
struct Delivery {
    guide: guide::Monitor,
    snapshot: AtomicBool,
    busy: AtomicBool,
    last: AtomicU64,
}
unsafe fn keep(v: id) -> id {
    if v == nil {
        nil
    } else {
        msg_send![v, retain]
    }
}
unsafe fn release(v: id) {
    if v != nil {
        let _: () = msg_send![v, release];
    }
}
unsafe fn num(x: f64) -> id {
    msg_send![class!(NSNumber),numberWithDouble:x]
}
unsafe fn dict(items: &[(&str, id)]) -> id {
    let d: id = msg_send![class!(NSMutableDictionary), dictionary];
    for (k, v) in items {
        let _: () = msg_send![d,setObject:*v forKey:string(k)];
    }
    d
}
unsafe fn filter(image: id, name: &str, params: &[(&str, id)]) -> id {
    msg_send![image,imageByApplyingFilter:string(name) withInputParameters:dict(params)]
}
unsafe fn scale(image: id, ratio: f64) -> id {
    let transform: id = msg_send![class!(NSAffineTransform), transform];
    let _: () = msg_send![transform,scaleBy:ratio];
    filter(image, "CIAffineTransform", &[("inputTransform", transform)])
}
unsafe fn shared() -> id {
    static CONTEXT: OnceLock<usize> = OnceLock::new();
    *CONTEXT.get_or_init(|| {
        let c: id = msg_send![class!(CIContext),contextWithOptions:nil];
        keep(c) as usize
    }) as id
}
fn random(s: &mut u64, a: f64, b: f64) -> f64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    a + (b - a) * (*s % 1_000_000) as f64 / 1_000_000.
}
unsafe fn texture() -> id {
    static CG: OnceLock<usize> = OnceLock::new();
    *CG.get_or_init(||{
        let mut data=vec![128u8;TEXTURE*TEXTURE];let mut rng=5u64.wrapping_mul(SEED)|1;
        for _ in 0..900{
            let x=random(&mut rng,-10.,TEXTURE as f64+10.);let y=random(&mut rng,-10.,TEXTURE as f64+10.);
            let angle=(x/40.).sin()*0.9+(y/55.).cos()*0.7;let len=random(&mut rng,6.,16.);
            let gray=(random(&mut rng,0.36,0.66)*255.) as u8;let radius=random(&mut rng,1.6,3.4)*0.5;
            for k in 0..=(len*2.) as usize{let d=k as f64*0.5;let xx=x+d*angle.cos();let yy=y+d*angle.sin();
                for j in (yy-radius).floor() as i32..=(yy+radius).ceil() as i32{for i in (xx-radius).floor() as i32..=(xx+radius).ceil() as i32{
                    if (0..TEXTURE as i32).contains(&j)&&(0..TEXTURE as i32).contains(&i)&&(xx-i as f64).hypot(yy-j as f64)<=radius{data[j as usize*TEXTURE+i as usize]=gray;}
                }}
            }
        }
        let bytes:id=msg_send![class!(NSData),dataWithBytes:data.as_ptr() length:data.len()];let cs=CGColorSpaceCreateDeviceGray();
        let ci:id=msg_send![class!(CIImage),imageWithBitmapData:bytes bytesPerRow:TEXTURE size:NSSize::new(TEXTURE as f64,TEXTURE as f64) format:kCIFormatL8 colorSpace:cs];CGColorSpaceRelease(cs);
        if ci==nil{return 0;}let transform:id=msg_send![class!(NSAffineTransform),transform];
        keep(filter(ci,"CIAffineTile",&[("inputTransform",transform)])) as usize
    }) as id
}
unsafe fn effect(image: id, style: usize) -> id {
    let bounds: NSRect = msg_send![image, extent];
    let width = bounds.size.width.max(1.);
    if style == PIXEL {
        let img = scale(image, PIXEL_WIDTH / width);
        return filter(
            filter(
                img,
                TINT,
                &[("inputSaturation", num(1.25)), ("inputContrast", num(1.12))],
            ),
            "CIColorPosterize",
            &[(QUALITY, num(5.))],
        );
    }
    let img = if width > PAINT_WIDTH {
        scale(image, PAINT_WIDTH / width)
    } else {
        image
    };
    let e: NSRect = msg_send![img, extent];
    static KERNEL: OnceLock<usize> = OnceLock::new();
    let kernel = *KERNEL.get_or_init(|| {
        let k: id = msg_send![class!(CIKernel),kernelWithString:string(SHADER)];
        keep(k) as usize
    }) as id;
    let mut paint = nil;
    if kernel != nil {
        let clamped: id = msg_send![img, imageByClampingToExtent];
        let args: id = msg_send![class!(NSArray),arrayWithObject:clamped];
        let roi = ConcreteBlock::new(|_: i32, r: NSRect| {
            rect(
                r.origin.x - ROI,
                r.origin.y - ROI,
                r.size.width + 2. * ROI,
                r.size.height + 2. * ROI,
            )
        })
        .copy();
        paint = msg_send![kernel,applyWithExtent:e roiCallback:&*roi arguments:args];
    }
    if paint == nil {
        paint = filter(img, "CIMedianFilter", &[]);
    }
    paint = filter(
        paint,
        TINT,
        &[("inputSaturation", num(1.35)), ("inputContrast", num(1.08))],
    );
    let tex = texture();
    if tex != nil {
        let clipped: id = msg_send![tex,imageByCroppingToRect:e];
        paint = filter(
            clipped,
            "CISoftLightBlendMode",
            &[("inputBackgroundImage", paint)],
        );
    }
    msg_send![paint,imageByCroppingToRect:e]
}
pub(super) unsafe fn convert(ci: id) -> id {
    let extent: NSRect = msg_send![ci, extent];
    let bounds = rect(
        extent.origin.x.floor(),
        extent.origin.y.floor(),
        extent.size.width.round().max(1.),
        extent.size.height.round().max(1.),
    );
    let cg: id = msg_send![shared(),createCGImage:ci fromRect:bounds];
    if cg == nil {
        return nil;
    }
    let rep: id = msg_send![class!(NSBitmapImageRep), alloc];
    let rep: id = msg_send![rep,initWithCGImage:cg];
    CGImageRelease(cg);
    rep
}
extern "C" fn frame(d: &Object, _: Sel, _: id, sample: *const c_void, _: id) {
    unsafe {
        let state = &*(*d.get_ivar::<usize>(STATE) as *const Delivery);
        let buf = CMSampleBufferGetImageBuffer(sample);
        if !buf.is_null() && state.snapshot.swap(false, Ordering::AcqRel) {
            let image: id = msg_send![class!(CIImage),imageWithCVPixelBuffer:buf];
            if image != nil {
                let rep = convert(image);
                if rep != nil {
                    let _: () = msg_send![d,performSelectorOnMainThread:sel!(instantFrame:) withObject:rep waitUntilDone:NO];
                    release(rep);
                }
            }
        }
        state.guide.sample(buf);
        if *d.get_ivar::<usize>(STYLE) == 0 {
            return;
        }
        let now = (SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64()
            * SECOND) as u64;
        if now.saturating_sub(state.last.load(Ordering::Relaxed)) < FPS_MS
            || state.busy.swap(true, Ordering::AcqRel)
        {
            return;
        }
        let pool = NSAutoreleasePool::new(nil);
        let buf = CMSampleBufferGetImageBuffer(sample);
        let rep = if buf.is_null() {
            nil
        } else {
            let image: id = msg_send![class!(CIImage),imageWithCVPixelBuffer:buf];
            if image == nil {
                nil
            } else {
                convert(effect(image, *d.get_ivar(STYLE)))
            }
        };
        if rep != nil {
            let _: () = msg_send![d,performSelectorOnMainThread:sel!(mirrorImage:) withObject:rep waitUntilDone:NO];
            release(rep);
        } else {
            state.busy.store(false, Ordering::Release);
        }
        state.last.store(now, Ordering::Relaxed);
        let _: () = msg_send![pool, drain];
    }
}
pub(super) unsafe fn request_snapshot(view: id) -> bool {
    let d: id = *(*view).get_ivar(DELEGATE);
    if d == nil {
        return false;
    }
    let s = &*(*(*d).get_ivar::<usize>(STATE) as *const Delivery);
    s.snapshot.store(true, Ordering::Release);
    true
}
extern "C" fn instant_frame(d: &Object, _: Sel, rep: id) {
    unsafe {
        let view: id = *d.get_ivar(OWNER);
        if std::ptr::eq(*(*view).get_ivar::<id>(DELEGATE), d) {
            cassette::fallback_frame(view, rep);
        }
    }
}
extern "C" fn received(d: &Object, _: Sel, rep: id) {
    unsafe {
        let state = &*(*d.get_ivar::<usize>(STATE) as *const Delivery);
        state.busy.store(false, Ordering::Release);
        let owner: id = *d.get_ivar(OWNER);
        if !std::ptr::eq(*(*owner).get_ivar::<id>(DELEGATE), d) {
            return;
        }
        release(*(*owner).get_ivar(LAST));
        (*owner).set_ivar(LAST, keep(rep));
        present(owner);
        let _: () = msg_send![child(owner,SAVE),setEnabled:YES];
    }
}
pub(super) unsafe fn present(view: id) {
    let rep: id = *(*view).get_ivar(LAST);
    if rep == nil {
        return;
    }
    let overlay = child(view, FACE);
    let layer: id = *(*view).get_ivar(PAINT_LAYER);
    let image: id = msg_send![rep, CGImage];
    let _: () = msg_send![class!(CATransaction), begin];
    let _: () = msg_send![class!(CATransaction),setDisableActions:YES];
    let _: () = msg_send![layer,setContents:image];
    let _: () = msg_send![layer,setContentsGravity:string("resizeAspectFill")];
    let _: () =
        msg_send![layer,setMagnificationFilter:string(if mode()==PIXEL{"nearest"}else{"linear"})];
    let _: () = msg_send![layer,setValue:num(if mirror_enabled(){-1.}else{1.}) forKeyPath:string("transform.scale.x")];
    let _: () = msg_send![class!(CATransaction), commit];
    let _: () = msg_send![overlay,setHidden:NO];
}
unsafe fn delegate(view: id, style: usize) -> id {
    const NAME: &str = "RoostMirrorEffectReceiver";
    let class = Class::get(NAME).unwrap_or_else(|| {
        let mut ty = ClassDecl::new(NAME, class!(NSObject)).unwrap();
        ty.add_ivar::<id>(OWNER);
        ty.add_ivar::<usize>(STYLE);
        ty.add_ivar::<usize>(STATE);
        ty.add_method(
            sel!(captureOutput:didOutputSampleBuffer:fromConnection:),
            frame as extern "C" fn(&Object, Sel, id, *const c_void, id),
        );
        ty.add_method(
            sel!(instantFrame:),
            instant_frame as extern "C" fn(&Object, Sel, id),
        );
        ty.add_method(
            sel!(mirrorImage:),
            received as extern "C" fn(&Object, Sel, id),
        );
        ty.add_method(sel!(dealloc), dispose as extern "C" fn(&mut Object, Sel));
        ty.register()
    });
    let d: id = msg_send![class, new];
    (*d).set_ivar(OWNER, keep(view));
    (*d).set_ivar(STYLE, style);
    (*d).set_ivar(
        STATE,
        Box::into_raw(Box::new(Delivery {
            busy: AtomicBool::new(false),
            last: AtomicU64::new(0),
            guide: guide::Monitor::new(),
            snapshot: AtomicBool::new(false),
        })) as usize,
    );
    d
}
extern "C" fn dispose(d: &mut Object, _: Sel) {
    unsafe {
        release(*d.get_ivar(OWNER));
        drop(Box::from_raw(*d.get_ivar::<usize>(STATE) as *mut Delivery));
        let _: () = msg_send![super(d, class!(NSObject)), dealloc];
    }
}
pub(super) unsafe fn monitor<'a>(view: id) -> Option<&'a guide::Monitor> {
    let d: id = *(*view).get_ivar(DELEGATE);
    if d == nil {
        return None;
    }
    let s = &*(*(*d).get_ivar::<usize>(STATE) as *const Delivery);
    Some(&s.guide)
}
pub(super) unsafe fn stop(view: id) {
    guide::stop(view);
    let out: id = *(*view).get_ivar(FRAME_OUTPUT);
    let d: id = *(*view).get_ivar(DELEGATE);
    (*view).set_ivar(DELEGATE, nil);
    if out != nil {
        let _: () = msg_send![out,setSampleBufferDelegate:nil queue:std::ptr::null_mut::<c_void>()];
        let session: id = *(*view).get_ivar(SESSION);
        if session != nil {
            let _: () = msg_send![session,removeOutput:out];
        }
        (*view).set_ivar(FRAME_OUTPUT, nil);
        release(out);
    }
    release(d);
    release(*(*view).get_ivar(LAST));
    (*view).set_ivar(LAST, nil);
    let overlay = child(view, FACE);
    let _: () = msg_send![overlay,setHidden:YES];
    let layer: id = *(*view).get_ivar(PAINT_LAYER);
    let _: () = msg_send![layer,setContents:nil];
}
fn mode() -> usize {
    match current() {
        Theme::Pixel => PIXEL,
        Theme::VanGogh => PAINT,
        _ => 0,
    }
}
fn enabled(style: usize) -> bool {
    match style {
        PIXEL => AVATAR.get(),
        PAINT => BRUSH.get(),
        _ => false,
    }
}
unsafe fn feed(view: id, style: usize) {
    let session: id = *(*view).get_ivar(SESSION);
    let style = if enabled(style) { style } else { 0 };
    let active: id = *(*view).get_ivar(DELEGATE);
    if active != nil && *(*active).get_ivar::<usize>(STYLE) == style {
        return;
    }
    stop(view);
    let preview: id = *(*view).get_ivar(PREVIEW);
    if preview == nil || session == nil {
        return;
    }
    let out: id = msg_send![class!(AVCaptureVideoDataOutput), new];
    let ok: BOOL = msg_send![session,canAddOutput:out];
    if ok != YES {
        release(out);
        return;
    }
    let n: id = msg_send![class!(NSNumber),numberWithUnsignedInt:BGRA];
    let settings: id = msg_send![class!(NSMutableDictionary),dictionaryWithObject:n forKey:kCVPixelBufferPixelFormatTypeKey];
    let (width, height) = if style == PAINT {
        (960., 540.)
    } else {
        (320., 180.)
    };
    let _: () = msg_send![settings,setObject:num(width) forKey:kCVPixelBufferWidthKey];
    let _: () = msg_send![settings,setObject:num(height) forKey:kCVPixelBufferHeightKey];
    let _: () = msg_send![out,setVideoSettings:settings];
    let _: () = msg_send![out,setAlwaysDiscardsLateVideoFrames:YES];
    let d = delegate(view, style);
    let q = dispatch_queue_create(BUNDLE_QUEUE.as_ptr().cast(), std::ptr::null());
    let _: () = msg_send![out,setSampleBufferDelegate:d queue:q];
    dispatch_release(q);
    (*view).set_ivar(DELEGATE, d);
    (*view).set_ivar(FRAME_OUTPUT, out);
    let _: () = msg_send![session,addOutput:out];
    guide::run(view);
    let connection: id = msg_send![out,connectionWithMediaType:AVMediaTypeVideo];
    if connection != nil {
        let can: BOOL = msg_send![connection, isVideoMirroringSupported];
        if can == YES {
            let _: () = msg_send![connection,setAutomaticallyAdjustsVideoMirroring:NO];
            let _: () = msg_send![connection,setVideoMirrored:NO];
        }
    }
}
unsafe fn rgb(c: [f64; 3]) -> id {
    msg_send![class!(NSColor),colorWithSRGBRed:c[0] green:c[1] blue:c[2] alpha:1.0f64]
}
pub(super) unsafe fn refresh(view: id) {
    let style = mode();
    feed(view, style);
    let on = enabled(style);
    let controls = child(view, TOGGLE);
    let shot = child(view, SAVE);
    let _: () = msg_send![controls,setHidden:if style==0{YES}else{NO}];
    let _: () = msg_send![shot,setHidden:if !on||status()!=AUTHORIZED{YES}else{NO}];
    let _: () = msg_send![shot,setEnabled:if *(*view).get_ivar::<id>(LAST)==nil{NO}else{YES}];
    let host = child(view, HOST);
    let layer: id = msg_send![host, layer];
    let radius = match style {
        PIXEL => 0.,
        PAINT => 6.,
        _ => PREVIEW_RADIUS,
    };
    let _: () = msg_send![layer,setCornerRadius:radius];
    let _: () = msg_send![layer,setBorderWidth:if style==0{0.}else{3.0f64}];
    if style != 0 {
        let border = rgb(if style == PIXEL {
            COLOR_LILAC
        } else {
            COLOR_PAINT
        });
        let cg: id = msg_send![border, CGColor];
        let _: () = msg_send![layer,setBorderColor:cg];
    }
    for (tag, raw_x, raw_y) in [(FLIP, DETAILS_X, 55.), (LAMP, DETAILS_X, 19.)] {
        let standard = style == 0;
        let x = if standard || tag == FLIP {
            raw_x
        } else {
            DETAILS_X + 119.
        };
        let b = child(view, tag);
        let _: () = msg_send![b,setFrame:rect(x,if standard{raw_y}else{19.},if standard{DETAILS_WIDTH}else{115.},28.)];
    }
    if style == 0 {
        return;
    }
    let pixel = style == PIXEL;
    let _: () = msg_send![controls,setTitle:if pixel{title("Selfie 8-bit","8-bit selfie")}else{title("Nét cọ","Brushwork")}];
    let _: () = msg_send![shot,setTitle:if pixel{title("Chụp avatar","Save avatar")}else{title("Chụp chân dung","Save portrait")}];
    for (btn, selected) in [(controls, on), (shot, true)] {
        let c = if selected {
            if pixel {
                COLOR_GOLD
            } else {
                COLOR_PAINT
            }
        } else if pixel {
            COLOR_DARK
        } else {
            COLOR_INK
        };
        let bg = rgb(c);
        let cg: id = msg_send![bg, CGColor];
        let bl: id = msg_send![btn, layer];
        let _: () = msg_send![bl,setBackgroundColor:cg];
        let _: () = msg_send![bl,setCornerRadius:if pixel{0.0f64}else{8.0f64}];
        let _: () = msg_send![btn,setContentTintColor:rgb(if selected{COLOR_INK}else{COLOR_LILAC})];
    }
}
extern "C" fn toggle(view: &Object, _: Sel, _: id) {
    unsafe {
        match mode() {
            PIXEL => AVATAR.set(!AVATAR.get()),
            PAINT => BRUSH.set(!BRUSH.get()),
            _ => return,
        }
        refresh(view as *const _ as id);
    }
}
pub(super) unsafe fn png(rep: id, pixel: bool, mirrored: bool) -> id {
    let cg: id = msg_send![rep, CGImage];
    let mut image: id = msg_send![class!(CIImage),imageWithCGImage:cg];
    if mirrored {
        image = msg_send![image,imageByApplyingOrientation:FLIP_ORIENTATION];
    }
    if pixel {
        let nearest: id = msg_send![image, imageBySamplingNearest];
        image = scale(nearest, UPSCALE);
    }
    let out = convert(image);
    if out == nil {
        return nil;
    }
    let opts: id = msg_send![class!(NSDictionary), dictionary];
    let bytes: id = msg_send![out,representationUsingType:PNG properties:opts];
    release(out);
    bytes
}
pub(super) unsafe fn write_snapshot(bytes: id, prefix: id) -> id {
    let fm: id = msg_send![class!(NSFileManager), defaultManager];
    let roots: id = msg_send![fm,URLsForDirectory:PICTURES_DIRECTORY inDomains:USER_DOMAIN];
    let root: id = msg_send![roots, firstObject];
    write_snapshot_in(root, bytes, prefix)
}
pub(super) unsafe fn write_snapshot_in(root: id, bytes: id, prefix: id) -> id {
    let fm: id = msg_send![class!(NSFileManager), defaultManager];
    if root == nil {
        return nil;
    }
    let dir: id =
        msg_send![root,URLByAppendingPathComponent:string(PHOTOS_DIRECTORY) isDirectory:YES];
    let ready: BOOL = msg_send![fm,createDirectoryAtURL:dir withIntermediateDirectories:YES attributes:nil error:nil];
    if ready != YES {
        return nil;
    }
    let uuid: id = msg_send![class!(NSUUID), UUID];
    let unique: id = msg_send![uuid, UUIDString];
    let stem: id = msg_send![prefix,stringByAppendingString:string(" ")];
    let stem: id = msg_send![stem,stringByAppendingString:unique];
    let filename: id = msg_send![stem,stringByAppendingPathExtension:string("png")];
    let url: id = msg_send![dir,URLByAppendingPathComponent:filename];
    let ok: BOOL = msg_send![bytes,writeToURL:url options:NO_OVERWRITE error:nil];
    if ok == YES {
        url
    } else {
        nil
    }
}
extern "C" fn capture(view: &Object, _: Sel, _: id) {
    unsafe {
        let view = view as *const _ as id;
        let rep: id = *(*view).get_ivar(LAST);
        if rep == nil {
            return;
        }
        let pixel = mode() == PIXEL;
        let bytes = png(rep, pixel, mirror_enabled());
        if bytes == nil {
            return;
        }
        let prefix = if pixel {
            string("Avatar 8-bit")
        } else {
            title("Chân dung", "Portrait")
        };
        let url = write_snapshot(bytes, prefix);
        if url != nil {
            crate::tray::add_url(url);
            let _: () = msg_send![child(view,SAVE),setTitle:title("Đã lưu ✓","Saved ✓")];
        }
    }
}
pub(super) unsafe fn register(ty: &mut ClassDecl) {
    for key in [FRAME_OUTPUT, DELEGATE, LAST, PAINT_LAYER] {
        ty.add_ivar::<id>(key);
    }
    ty.add_method(
        sel!(changeMirrorEffect:),
        toggle as extern "C" fn(&Object, Sel, id),
    );
    ty.add_method(
        sel!(saveMirrorPhoto:),
        capture as extern "C" fn(&Object, Sel, id),
    );
}
pub(super) unsafe fn setup(view: id) {
    let host = child(view, HOST);
    let overlay: id = msg_send![class!(NSImageView), new];
    attach(
        host,
        overlay,
        FACE,
        rect(0., 0., PREVIEW_WIDTH, PREVIEW_HEIGHT),
    );
    let _: () = msg_send![overlay,setWantsLayer:YES];
    let overlay_layer: id = msg_send![overlay, layer];
    let _: () = msg_send![overlay_layer,setZPosition:1.0f64];
    let frame_layer: id = msg_send![class!(CALayer), layer];
    let _: () = msg_send![frame_layer,setFrame:rect(0.,0.,PREVIEW_WIDTH,PREVIEW_HEIGHT)];
    let _: () = msg_send![frame_layer,setMasksToBounds:YES];
    let _: () = msg_send![overlay_layer,addSublayer:frame_layer];
    (*view).set_ivar(PAINT_LAYER, frame_layer);
    let _: () = msg_send![overlay,setHidden:YES];
    release(overlay);
    let toggle = button(
        view,
        view,
        TOGGLE,
        string(""),
        "wand.and.stars",
        sel!(changeMirrorEffect:),
        rect(DETAILS_X, 55., 115., 28.),
    );
    let save = button(
        view,
        view,
        SAVE,
        string(""),
        "camera",
        sel!(saveMirrorPhoto:),
        rect(DETAILS_X + 119., 55., 115., 28.),
    );
    background(toggle, 0.12, 8.);
    background(save, 0.12, 8.);
    refresh(view);
}

#[test]
fn synthetic_frames_use_pixel_grid_and_keep_portrait_resolution() {
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let color: id = msg_send![class!(CIColor),colorWithRed:0.7f64 green:0.3f64 blue:0.4f64];
        let full: id = msg_send![class!(CIImage),imageWithColor:color];
        let frame: id = msg_send![full,imageByCroppingToRect:rect(0.,0.,640.,320.)];
        for (style, width, height) in [(PIXEL, 896isize, 448isize), (PAINT, 640, 320)] {
            let rep = convert(effect(frame, style));
            assert_ne!(rep, nil);
            let data = png(rep, style == PIXEL, true);
            assert_ne!(data, nil);
            let saved: id = msg_send![class!(NSBitmapImageRep),imageRepWithData:data];
            let w: isize = msg_send![saved, pixelsWide];
            let h: isize = msg_send![saved, pixelsHigh];
            assert_eq!((w, h), (width, height));
            release(rep);
        }
        let _: () = msg_send![pool, drain];
    }
}
