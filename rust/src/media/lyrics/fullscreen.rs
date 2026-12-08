pub(super) mod karaoke;
pub(super) mod vocals;
use super::*;

const SCREEN_MARGIN: f64 = 0.08;
const COLUMN_GAP: f64 = 0.06;
const COVER_FRACTION: f64 = 0.28;
const COVER_MAX: f64 = 380.;
const VERTICAL_PAD: f64 = 60.;
const CONTROL: f64 = 42.;
const SIDE_DETAILS_HEIGHT: f64 = 295.;
const LINE_GAP: f64 = 22.;
const DARK_AQUA: &str = "NSAppearanceNameDarkAqua";
const BORDERLESS: usize = 0;
const BUFFERED: usize = 2;
const WINDOW_LEVEL: isize = 25;
const ACROSS_SPACES: usize = 1 | (1 << 8);
const FILL: isize = 1;
const BACKDROP_SAMPLE: f64 = 3.;
const BACKDROP_DRIFT: f64 = 120.;
const BACKDROP_OPACITY: f32 = 0.58;

struct Reader {
    window: id,
    background: id,
    cover: id,
    title: id,
    artist: id,
    progress: id,
    elapsed: id,
    duration: id,
    scroll: id,
    status: id,
    controls: [id; 5],
    source: id,
    clock: id,
    karaoke: karaoke::Karaoke,
    vocals: vocals::Vocals,
    media: id,
    selected: Option<usize>,
    rows: Vec<id>,
    size: f64,
}
thread_local! {static READER: RefCell<Option<Reader>>=const{RefCell::new(None)};}
pub(super) fn opened() -> bool {
    READER.with_borrow(Option::is_some)
}
unsafe fn style_text(parent: id, r: NSRect, size: f64, bold: bool) -> id {
    let field = label(parent, r, size, bold);
    let color: id = msg_send![class!(NSColor), whiteColor];
    let _: () = msg_send![field,setTextColor:color];
    field
}
unsafe fn image(parent: id, rect: NSRect) -> id {
    let view: id = msg_send![class!(NSImageView), new];
    let _: () = msg_send![view,setImageScaling:FILL];
    place(parent, view, rect);
    let _: () = msg_send![view, release];
    view
}
unsafe fn backdrop(r: &Reader, art: id) {
    let prior: id = msg_send![r.cover, image];
    if prior == art {
        return;
    }
    let _: () = msg_send![r.cover,setImage:art];
    let tiny: id = if art == nil {
        nil
    } else {
        let sample = NSSize::new(BACKDROP_SAMPLE, BACKDROP_SAMPLE);
        let v: id = msg_send![class!(NSImage), alloc];
        let v: id = msg_send![v,initWithSize:sample];
        let v: id = msg_send![v, autorelease];
        let _: () = msg_send![v, lockFocus];
        let _: () = msg_send![art,drawInRect:area(0.,0.,sample.width,sample.height) fromRect:area(0.,0.,0.,0.) operation:2usize fraction:1f64];
        let _: () = msg_send![v, unlockFocus];
        v
    };
    let _: () = msg_send![r.background,setImage:tiny];
}
unsafe fn screen_frame() -> NSRect {
    let screens: id = msg_send![class!(NSScreen), screens];
    let count: usize = msg_send![screens, count];
    let p: NSPoint = msg_send![class!(NSEvent), mouseLocation];
    for i in 0..count {
        let screen: id = msg_send![screens,objectAtIndex:i];
        let f: NSRect = msg_send![screen, frame];
        if p.x >= f.origin.x
            && p.x < f.origin.x + f.size.width
            && p.y >= f.origin.y
            && p.y < f.origin.y + f.size.height
        {
            return f;
        }
    }
    let main: id = msg_send![class!(NSScreen), mainScreen];
    msg_send![main, frame]
}
unsafe fn shortcut(b: id, key: &str) {
    let _: () = msg_send![b,setKeyEquivalent:string(key)];
    let _: () = msg_send![b,setKeyEquivalentModifierMask:0usize];
}
unsafe fn build(media: id) -> Reader {
    let frame = screen_frame();
    let w = frame.size.width;
    let h = frame.size.height;
    let cls = Class::get("RoostLyricsWindow").unwrap_or_else(|| {
        extern "C" fn accepts(_: &Object, _: Sel) -> BOOL {
            YES
        }
        let mut decl = ClassDecl::new("RoostLyricsWindow", class!(NSWindow)).unwrap();
        decl.add_method(
            sel!(canBecomeKeyWindow),
            accepts as extern "C" fn(&Object, Sel) -> BOOL,
        );
        decl.register()
    });
    let window: id = msg_send![cls, alloc];
    let window: id =
        msg_send![window,initWithContentRect:frame styleMask:BORDERLESS backing:BUFFERED defer:NO];
    let _: () = msg_send![window,setReleasedWhenClosed:NO];
    let _: () =
        msg_send![window,setTitle:localized("Lời bài hát toàn màn hình","Full-screen lyrics")];
    let _: () = msg_send![window,setLevel:WINDOW_LEVEL];
    let _: () = msg_send![window,setHasShadow:NO];
    let _: () = msg_send![window,setCollectionBehavior:ACROSS_SPACES];
    let black: id = msg_send![class!(NSColor), blackColor];
    let _: () = msg_send![window,setBackgroundColor:black];
    let dark: id = msg_send![class!(NSAppearance),appearanceNamed:string(DARK_AQUA)];
    let _: () = msg_send![window,setAppearance:dark];
    let root: id = msg_send![window, contentView];
    let diagonal = w.hypot(h);
    let bg = image(
        root,
        area((w - diagonal) / 2., (h - diagonal) / 2., diagonal, diagonal),
    );
    let _: () = msg_send![bg,setWantsLayer:YES];
    let lay: id = msg_send![bg, layer];
    let _: () = msg_send![lay,setOpacity:BACKDROP_OPACITY];
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let reduced: BOOL = msg_send![ws, accessibilityDisplayShouldReduceMotion];
    let power: id = msg_send![class!(NSProcessInfo), processInfo];
    let low: BOOL = msg_send![power, isLowPowerModeEnabled];
    if reduced == NO && low == NO {
        let rot = string("transform.rotation.z");
        let a: id = msg_send![class!(CABasicAnimation),animationWithKeyPath:rot];
        let end: id = msg_send![class!(NSNumber),numberWithDouble:std::f64::consts::TAU];
        let _: () = msg_send![a,setToValue:end];
        let _: () = msg_send![a,setDuration:BACKDROP_DRIFT];
        let _: () = msg_send![a,setRepeatCount:f32::MAX];
        let _: () = msg_send![lay,addAnimation:a forKey:rot];
    }
    let left = w * SCREEN_MARGIN;
    let side = cover_size(w, h);
    let top = (h + side + SIDE_DETAILS_HEIGHT) / 2.;
    let bottom = top - side;
    let cover = image(root, area(left, bottom, side, side));
    let _: () = msg_send![cover,setWantsLayer:YES];
    let layer: id = msg_send![cover, layer];
    let _: () = msg_send![layer,setCornerRadius:14f64];
    let _: () = msg_send![layer,setMasksToBounds:YES];
    let title = style_text(root, area(left, bottom - 53., side, 36.), 26., true);
    let artist = style_text(root, area(left, bottom - 80., side, 28.), 18., false);
    let progress: id = msg_send![class!(NSProgressIndicator), new];
    let _: () = msg_send![progress,setIndeterminate:NO];
    let _: () = msg_send![progress,setControlSize:1usize];
    place(root, progress, area(left, bottom - 106., side, 14.));
    let _: () = msg_send![progress, release];
    let elapsed = style_text(root, area(left, bottom - 126., side / 2., 20.), 12., false);
    let duration = style_text(
        root,
        area(left + side / 2., bottom - 126., side / 2., 20.),
        12.,
        false,
    );
    let _: () = msg_send![duration,setAlignment:2isize];
    let mut controls = [nil; 5];
    for (i, (tag, icon, vi, en)) in [
        (SHUFFLE, "shuffle", "Trộn bài", "Shuffle"),
        (PREVIOUS, "backward.fill", "Bài trước", "Previous"),
        (PLAY, "play.fill", "Phát hoặc tạm dừng", "Play or pause"),
        (NEXT, "forward.fill", "Bài tiếp", "Next"),
        (REPEAT, "repeat", "Lặp lại", "Repeat"),
    ]
    .into_iter()
    .enumerate()
    {
        let b = button(
            media,
            symbol(icon, en),
            sel!(mediaAction:),
            localized(vi, en),
        );
        let point = if tag == PLAY { 32. } else { 22. };
        let config: id = msg_send![class!(NSImageSymbolConfiguration),configurationWithPointSize:point weight:0.3f64];
        let _: () = msg_send![b,setSymbolConfiguration:config];
        let _: () = msg_send![b,setTag:tag];
        if tag == PLAY {
            shortcut(b, " ")
        }
        let x = left + (side / 5.) * (i as f64 + 0.5) - CONTROL / 2.;
        place(root, b, area(x, bottom - 169., CONTROL, CONTROL));
        controls[i] = b;
    }
    let source = button(
        media,
        symbol("music.note", ""),
        sel!(mediaAction:),
        localized("Mở trình phát", "Open player"),
    );
    let _: () = msg_send![source,setTag:SOURCE_BADGE];
    let _: () = msg_send![source,setImageScaling:2usize];
    place(root, source, area(left + side - 30., bottom - 6., 36., 36.));
    let right = left + side + w * COLUMN_GAP;
    let viewport = area(right, VERTICAL_PAD, w - left - right, h - 2. * VERTICAL_PAD);
    let status = style_text(
        root,
        area(right, h / 2. - 20., viewport.size.width, 45.),
        22.,
        true,
    );
    let scroll: id = msg_send![class!(NSScrollView), new];
    let _: () = msg_send![scroll,setDrawsBackground:NO];
    let _: () = msg_send![scroll,setHasVerticalScroller:YES];
    let _: () = msg_send![scroll,setAutohidesScrollers:YES];
    place(root, scroll, viewport);
    let _: () = msg_send![scroll, release];
    let close = button(
        media,
        symbol("xmark", ""),
        sel!(closeLyrics:),
        localized("Đóng (Esc)", "Close (Esc)"),
    );
    shortcut(close, "\u{1b}");
    place(root, close, area(w - 64., h - 64., 36., 36.));
    let _: () = msg_send![window,setFrame:frame display:YES];
    Reader {
        window,
        background: bg,
        cover,
        title,
        artist,
        progress,
        elapsed,
        duration,
        scroll,
        status,
        controls,
        source,
        clock: nil,
        vocals: vocals::Vocals::new(root, media, left, bottom - 255., side),
        karaoke: karaoke::Karaoke::new(
            root,
            media,
            area(left + (side - 120.) / 2., bottom - 208., 120., 32.),
        ),
        media,
        selected: None,
        rows: vec![],
        size: (w / 42.).clamp(26., 42.),
    }
}
pub(super) extern "C" fn open(view: &Object, _: Sel, _: id) {
    unsafe {
        if opened() {
            return;
        }
        let reader = build(view as *const Object as id);
        let win = reader.window;
        READER.replace(Some(reader));
        LAST.with_borrow(|(s, _)| metadata(s));
        PANEL.with_borrow(|p| {
            if let Some(p) = p {
                if p.lines.is_empty() {
                    let msg: id = msg_send![p.status, stringValue];
                    status(msg);
                } else {
                    document(&p.lines, p.media);
                    highlight(p.current);
                }
            }
        });
        let app: id = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![app,activateIgnoringOtherApps:YES];
        let _: () = msg_send![win,makeKeyAndOrderFront:nil];
    }
}
pub(super) extern "C" fn close(view: &Object, _: Sel, _: id) {
    unsafe {
        if let Some(mut r) = READER.take() {
            r.karaoke.stop();
            r.vocals.stop(r.media);
            if r.clock != nil {
                let _: () = msg_send![r.clock, invalidate];
            }
            let _: () = msg_send![r.window,orderOut:nil];
            let _: () = msg_send![r.window, release];
        }
        let media = view as *const Object as id;
        let hidden: BOOL = msg_send![media, isHiddenOrHasHiddenAncestor];
        if hidden == YES || crate::tabs::is_collapsed() {
            hide();
        } else {
            paint(media);
        }
    }
}
pub(super) unsafe fn status(msg: id) {
    READER.with_borrow_mut(|r| {
        if let Some(r) = r {
            let _: () = msg_send![r.status,setStringValue:msg];
            let _: () = msg_send![r.status,setHidden:NO];
            let _: () = msg_send![r.scroll,setHidden:YES];
            r.karaoke.reset(&[]);
            r.rows.clear();
            r.selected = None;
        }
    })
}
unsafe fn position(r: &Reader, s: &Snapshot, pos: f64) {
    let _: () = msg_send![r.progress,setDoubleValue:pos];
    let _: () = msg_send![r.elapsed,setStringValue:string(&time_label(pos.min(s.duration)))];
}
pub(super) extern "C" fn progress(_: &Object, _: Sel, _: id) {
    unsafe {
        READER.with_borrow(|r| {
            if let Some(r) = r {
                LAST.with_borrow(|(s, t)| position(r, s, s.position + t.elapsed().as_secs_f64()));
            }
        })
    }
}
pub(super) unsafe fn metadata(s: &Snapshot) {
    READER.with_borrow_mut(|r| {
        if let Some(r) = r {
            refresh_metadata(r, s);
        }
    });
}
unsafe fn refresh_metadata(r: &mut Reader, s: &Snapshot) {
    r.vocals.track(s);
    r.vocals.sync(r.selected);
    backdrop(r, s.art);
    let _: () = msg_send![r.title,setStringValue:string(&s.title)];
    let _: () = msg_send![r.artist,setStringValue:string(&s.artist)];
    let _: () =
        msg_send![r.controls[2],setImage:symbol(if s.playing{"pause.fill"}else{"play.fill"},"")];
    for (i, mode) in [(0, s.shuffle), (4, s.repeat_mode)] {
        let b = r.controls[i];
        let _: () = msg_send![b,setHidden:if mode==0{YES}else{NO}];
        let c: id = if mode > MODE_OFF {
            msg_send![class!(NSColor), controlAccentColor]
        } else {
            msg_send![class!(NSColor), whiteColor]
        };
        let _: () = msg_send![b,setContentTintColor:c];
    }
    let _: () = msg_send![r.controls[4],setImage:symbol(if s.repeat_mode==MODE_ONE{"repeat.1"}else{"repeat"},"")];
    let _: () = msg_send![r.progress,setMaxValue:s.duration];
    let _: () = msg_send![r.duration,setStringValue:string(&time_label(s.duration))];
    position(r, s, s.position);
    for v in [r.progress, r.elapsed, r.duration] {
        let _: () = msg_send![v,setHidden:if s.duration>0.{NO}else{YES}];
    }
    update_source_badge(r.source, &s.source);
    if s.playing && s.duration > 0. {
        if r.clock == nil {
            r.clock = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:PLAYER_TICK target:r.media selector:sel!(fullProgress:) userInfo:nil repeats:YES];
        }
    } else if r.clock != nil {
        let _: () = msg_send![r.clock, invalidate];
        r.clock = nil;
    }
}
pub(super) unsafe fn document(lines: &[Line], media: id) {
    READER.with_borrow_mut(|r| {
        if let Some(r) = r {
            render_document(r, lines, media);
        }
    })
}
unsafe fn render_document(r: &mut Reader, lines: &[Line], media: id) {
    r.karaoke.reset(lines);
    r.vocals.lines(lines);
    r.rows.clear();
    r.selected = None;
    let viewport: NSRect = msg_send![r.scroll, bounds];
    let width = viewport.size.width - 18.;
    let synced = lines[0].at.is_some();
    let font: id = msg_send![class!(NSFont),boldSystemFontOfSize:r.size];
    let mut rows = Vec::new();
    let mut total = 0.;
    if !synced {
        rows.push((style_note(), LINE_GAP * 2.));
        total += LINE_GAP * 2.;
    }
    for (i, line) in lines.iter().enumerate() {
        let row: id = if synced {
            let b: id = msg_send![class!(NSButton),buttonWithTitle:string(&line.words) target:media action:sel!(seekLyric:)];
            let _: () = msg_send![b,setBordered:NO];
            let _: () = msg_send![b,setAlignment:0isize];
            let _: () = msg_send![b,setTag:i as isize];
            tint(b, false);
            r.rows.push(b);
            b
        } else {
            msg_send![class!(NSTextField),wrappingLabelWithString:string(&line.words)]
        };
        theme::set_font(row, font);
        let cell: id = msg_send![row, cell];
        let _: () = msg_send![cell,setWraps:YES];
        let _: () = msg_send![cell,setLineBreakMode:0usize];
        let fit: NSSize = msg_send![cell,cellSizeForBounds:area(0.,0.,width,f64::MAX)];
        let height = fit.height.max(r.size * 1.3) + LINE_GAP;
        rows.push((row, height));
        total += height;
    }
    let padding = if synced {
        viewport.size.height * 0.35
    } else {
        0.
    };
    let h = (total + 2. * padding).max(viewport.size.height);
    let doc: id = msg_send![class!(NSView), alloc];
    let doc: id = msg_send![doc,initWithFrame:area(0.,0.,width,h)];
    let mut y = h - padding;
    for (row, height) in rows {
        y -= height;
        place(doc, row, area(0., y, width, height - LINE_GAP));
    }
    let _: () = msg_send![r.scroll,setDocumentView:doc];
    let _: () = msg_send![doc,scrollPoint:NSPoint::new(0.,h-viewport.size.height)];
    let _: () = msg_send![doc, release];
    let _: () = msg_send![r.scroll,setHidden:NO];
    let _: () = msg_send![r.status,setHidden:YES];
}
unsafe fn style_note() -> id {
    msg_send![class!(NSTextField),labelWithString:localized("Lời bài hát này chưa được đồng bộ với nhạc.","These lyrics aren't synced to the song yet.")]
}
pub(super) unsafe fn highlight(index: Option<usize>) {
    READER.with_borrow_mut(|r| {
        let Some(r) = r else { return };
        r.vocals.sync(index);
        if r.selected == index {
            karaoke::refresh(r);
            return;
        }
        karaoke::restore(r);
        if let Some(old) = r.selected.and_then(|i| r.rows.get(i)) {
            tint(*old, false);
        }
        r.selected = index;
        let Some(row) = index.and_then(|i| r.rows.get(i)).copied() else {
            return;
        };
        tint(row, true);
        karaoke::refresh(r);
        let f: NSRect = msg_send![row, frame];
        let doc: id = msg_send![r.scroll, documentView];
        let all: NSRect = msg_send![doc, bounds];
        let viewport: NSRect = msg_send![r.scroll, bounds];
        let y = (f.origin.y + (f.size.height - viewport.size.height) / 2.)
            .clamp(0., (all.size.height - viewport.size.height).max(0.));
        let _: () = msg_send![doc,scrollPoint:NSPoint::new(0.,y)];
    })
}

fn cover_size(width: f64, height: f64) -> f64 {
    const SHORT_DISPLAY_LIMIT: f64 = 0.52;
    (width * COVER_FRACTION)
        .min(COVER_MAX)
        .min(height * SHORT_DISPLAY_LIMIT)
        .min((height - SIDE_DETAILS_HEIGHT - 24.).max(1.))
}
#[test]
fn reader_layout_fits_short_displays_and_caps_large_artwork() {
    assert_eq!(cover_size(1920., 1080.), COVER_MAX);
    assert!(cover_size(800., 400.) + 2. * VERTICAL_PAD < 400.);
}
