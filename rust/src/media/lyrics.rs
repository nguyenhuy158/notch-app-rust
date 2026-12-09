mod fullscreen;
#[path = "lyrics/macos.rs"]
mod platform;
#[path = "../../../shared/lyrics.rs"]
mod source;
use super::*;
use source::{Line, Song};
use std::sync::atomic::{AtomicU64, Ordering};

const ONLINE: &str = "lyrics.enabled";
const DISPLAY: &str = "lyrics.inNotch";
const CONTENT_WIDTH: f64 = 310.;
const ROW: f64 = 23.;
const WINDOW: f64 = 82.;
const LEAD: f64 = 0.15;
const SEEK_LEAD: f64 = 0.05;
const TOGGLE_X: f64 = 285.;
const TOP: f64 = 100.;
const SWITCH: &str = "quote.bubble";
const LIMIT: usize = 4000;
struct Panel {
    media: id,
    pane: id,
    toggle: id,
    title: id,
    artist: id,
    art: id,
    scroll: id,
    status: id,
    key: Option<Song>,
    lines: Vec<Line>,
    rows: Vec<id>,
    current: Option<usize>,
    clock: id,
}
thread_local! {static PANEL:RefCell<Option<Panel>>=const{RefCell::new(None)};}
static REV: AtomicU64 = AtomicU64::new(0);
fn revision() -> u64 {
    REV.fetch_add(1, Ordering::SeqCst) + 1
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn network() -> bool {
    let value: id = msg_send![defaults(),objectForKey:string(ONLINE)];
    value == nil || {
        let yes: BOOL = msg_send![value, boolValue];
        yes == YES
    }
}
unsafe fn display() -> bool {
    let yes: BOOL = msg_send![defaults(),boolForKey:string(DISPLAY)];
    yes == YES
}
unsafe fn save(key: &str, on: bool) {
    let _: () = msg_send![defaults(),setBool:if on{YES}else{NO} forKey:string(key)];
}
fn area(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn place(parent: id, child: id, r: NSRect) {
    let _: () = msg_send![child,setFrame:r];
    let _: () = msg_send![parent,addSubview:child];
}
unsafe fn label(parent: id, r: NSRect, size: f64, bold: bool) -> id {
    let l: id = msg_send![class!(NSTextField),labelWithString:string("")];
    let f: id = if bold {
        msg_send![class!(NSFont),boldSystemFontOfSize:size]
    } else {
        msg_send![class!(NSFont),systemFontOfSize:size]
    };
    theme::set_font(l, f);
    let _: () = msg_send![l,setLineBreakMode:4isize];
    place(parent, l, r);
    l
}
unsafe fn button(media: id, icon: id, selector: Sel, help: id) -> id {
    let b: id = msg_send![class!(NSButton),buttonWithImage:icon target:media action:selector];
    let _: () = msg_send![b,setBordered:NO];
    let _: () = msg_send![b,setToolTip:help];
    let _: () = msg_send![b,setAccessibilityLabel:help];
    b
}
pub(super) unsafe fn install(media: id) {
    let pane: id = msg_send![class!(NSView), new];
    place(media, pane, area(0., 0., WIDTH, HEIGHT));
    let _: () = msg_send![pane, release];
    let _: () = msg_send![pane,setHidden:YES];
    let art: id = msg_send![class!(NSImageView), new];
    place(pane, art, area(16., TOP, 26., 26.));
    let _: () = msg_send![art, release];
    let title = label(pane, area(49., 110., 200., 17.), 12., true);
    let artist = label(pane, area(49., 96., 200., 15.), 10.5, false);
    let status = label(pane, area(20., 15., CONTENT_WIDTH, 55.), 13., false);
    let _: () = msg_send![status,setAlignment:1isize];
    let scroll: id = msg_send![class!(NSScrollView), new];
    place(pane, scroll, area(20., 8., CONTENT_WIDTH, WINDOW));
    let _: () = msg_send![scroll, release];
    let _: () = msg_send![scroll,setDrawsBackground:NO];
    let _: () = msg_send![scroll,setHasVerticalScroller:YES];
    let _: () = msg_send![scroll,setAutohidesScrollers:YES];
    let expand = button(
        media,
        symbol("arrow.up.left.and.arrow.down.right", ""),
        sel!(expandLyrics:),
        localized("Xem lời toàn màn hình", "Full-screen lyrics"),
    );
    place(pane, expand, area(TOGGLE_X - 28., TOP, 24., 22.));
    let toggle = button(
        media,
        symbol(SWITCH, ""),
        sel!(toggleLyrics:),
        localized("Lời bài hát", "Lyrics"),
    );
    place(media, toggle, area(TOGGLE_X, TOP, 24., 22.));
    let _: () = msg_send![toggle,setHidden:YES];
    PANEL.replace(Some(Panel {
        media,
        pane,
        toggle,
        art,
        title,
        artist,
        scroll,
        status,
        key: None,
        lines: vec![],
        rows: vec![],
        current: None,
        clock: nil,
    }));
}
pub(crate) unsafe fn preference(root: id, frame: NSRect) {
    let media = PANEL.with_borrow(|p| p.as_ref().map(|p| p.media));
    let Some(media) = media else { return };
    let title = localized("Tra lời bài hát qua LRCLIB", "Look up lyrics on LRCLIB");
    let item: id = msg_send![class!(NSButton),checkboxWithTitle:title target:media action:sel!(lyricsPreference:)];
    place(root, item, frame);
    let _: () = msg_send![item,setTarget:media];
    let _: () = msg_send![item,setState:network() as isize];
    let help = localized(
        "Khi mở Lời bài hát, gửi tên bài, nghệ sĩ, album và thời lượng đến LRCLIB.",
        "Opening Lyrics sends the title, artist, album and duration to LRCLIB.",
    );
    let _: () = msg_send![item,setToolTip:help];
}
fn song(s: &Snapshot) -> Song {
    Song {
        title: s.title.clone(),
        artist: s.artist.clone(),
        album: s.album.clone(),
        source: s.source.clone(),
        seconds: s.duration.round() as u64,
        youtube_app: s.youtube_app,
    }
}
unsafe fn stop(p: &mut Panel) {
    if p.clock != nil {
        let _: () = msg_send![p.clock, invalidate];
        let _: () = msg_send![p.clock, release];
        p.clock = nil;
    }
}
unsafe fn clear(p: &mut Panel) {
    stop(p);
    if p.key.take().is_some() {
        revision();
    }
    p.lines.clear();
    p.rows.clear();
    p.current = None;
}
pub(super) unsafe fn hide() {
    if fullscreen::opened() {
        return;
    }
    PANEL.with_borrow_mut(|p| {
        if let Some(p) = p {
            clear(p);
        }
    });
}
unsafe fn status(p: &Panel, message: id) {
    fullscreen::status(message);
    let _: () = msg_send![p.status,setStringValue:message];
    let _: () = msg_send![p.status,setHidden:NO];
    let _: () = msg_send![p.scroll,setHidden:YES];
}
type Job = (u64, usize, Song, bool);
unsafe fn work(rx: mpsc::Receiver<Job>) {
    for (version, address, song, online) in rx {
        let active = || REV.load(Ordering::SeqCst) == version;
        if !active() {
            continue;
        }
        let lines = source::load(&song, online, active);
        if !active() {
            continue;
        }
        let pool = NSAutoreleasePool::new(nil);
        let ptr = Box::into_raw(Box::new((version, lines))) as usize;
        let value: id = msg_send![class!(NSNumber),numberWithUnsignedInteger:ptr];
        let view = address as id;
        let _: () = msg_send![view,performSelectorOnMainThread:sel!(lyricsResult:) withObject:value waitUntilDone:NO];
        let _: () = msg_send![pool, drain];
    }
}
unsafe fn request(p: &Panel, song: Song) {
    static WORK: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
    let tx = WORK.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || work(rx));
        tx
    });
    let _ = tx.send((revision(), p.media as usize, song, network()));
}
pub(super) unsafe fn action_available(snapshot: &Snapshot) -> bool {
    network() && song(snapshot).supported()
}
pub(super) unsafe fn visible(snapshot: &Snapshot) -> bool {
    PANEL.with_borrow_mut(|p| {
        let Some(p) = p else { return false };
        let s = song(snapshot);
        let supported = s.supported();
        let on = supported && display();
        let _: () = msg_send![p.toggle,setHidden:if supported{NO}else{YES}];
        let _: () = msg_send![p.pane,setHidden:if on{NO}else{YES}];
        let x = if !on && theme::current() == Theme::Cassette {
            5.
        } else {
            TOGGLE_X
        };
        let y = if !on && theme::current() == Theme::Cassette {
            5.
        } else {
            TOP
        };
        let _: () = msg_send![p.toggle,setFrame:area(x,y,24.,22.)];
        let _: () = msg_send![p.toggle,setImage:symbol(if on{"quote.bubble.fill"}else{SWITCH},"")];
        if !on && !fullscreen::opened() {
            clear(p);
            return false;
        }
        fullscreen::metadata(snapshot);
        if !supported {
            clear(p);
            status(
                p,
                localized("Chưa có lời cho bài này", "No lyrics for this song yet"),
            );
            return false;
        }
        if p.key.as_ref() != Some(&s) {
            clear(p);
            p.key = Some(s.clone());
            let _: () = msg_send![p.title,setStringValue:string(&s.title)];
            let _: () = msg_send![p.artist,setStringValue:string(&s.artist)];
            status(p, localized("Đang tìm lời…", "Looking for lyrics…"));
            request(p, s);
        }
        let _: () = msg_send![p.art,setImage:snapshot.art];
        on
    })
}
unsafe fn tint(row: id, on: bool) {
    let color: id = if on {
        msg_send![class!(NSColor), labelColor]
    } else {
        msg_send![class!(NSColor), secondaryLabelColor]
    };
    let _: () = msg_send![row,setContentTintColor:color];
}
unsafe fn sync(p: &mut Panel) {
    stop(p);
    if p.lines.first().is_none_or(|l| l.at.is_none()) {
        return;
    }
    let (pos, playing) = LAST.with_borrow(|(s, t)| {
        (
            s.position
                + if s.playing {
                    t.elapsed().as_secs_f64()
                } else {
                    0.
                },
            s.playing,
        )
    });
    let pos = pos - crate::sound::vocal_delay();
    let next = p
        .lines
        .partition_point(|l| l.at.is_some_and(|t| t <= pos + LEAD));
    let current = next.checked_sub(1);
    fullscreen::highlight(current);
    if current != p.current {
        if let Some(i) = p.current {
            tint(p.rows[i], false)
        }
        p.current = current;
        if let Some(i) = current {
            tint(p.rows[i], true);
            let row = p.rows[i];
            let doc: id = msg_send![p.scroll, documentView];
            let bounds: NSRect = msg_send![row, frame];
            let all: NSRect = msg_send![doc, bounds];
            let y = (bounds.origin.y - (WINDOW - ROW) / 2.)
                .clamp(0., (all.size.height - WINDOW).max(0.));
            let _: () = msg_send![doc,scrollPoint:NSPoint::new(0.,y)];
        }
    }
    if playing {
        if let Some(t) = p.lines.get(next).and_then(|l| l.at) {
            let when = (t - pos - LEAD).max(SEEK_LEAD);
            let timer: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:when target:p.media selector:sel!(lyricsTick:) userInfo:nil repeats:NO];
            p.clock = msg_send![timer, retain];
        }
    }
}
pub(super) unsafe fn resync() {
    PANEL.with_borrow_mut(|p| {
        if let Some(p) = p {
            sync(p);
        }
    });
}
extern "C" fn tick(_: &Object, _: Sel, _: id) {
    unsafe {
        resync();
    }
}
unsafe fn plain_document(p: &Panel, lines: &[Line]) {
    let text = lines
        .iter()
        .map(|l| l.words.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let width = CONTENT_WIDTH - 14.;
    let words: id = msg_send![class!(NSTextField),wrappingLabelWithString:string(&text)];
    let font: id = msg_send![class!(NSFont),systemFontOfSize:15f64];
    theme::set_font(words, font);
    let cell: id = msg_send![words, cell];
    let required: NSSize = msg_send![cell,cellSizeForBounds:area(0.,0.,width,f64::MAX)];
    let height = (required.height.ceil() + ROW).max(WINDOW);
    let doc: id = msg_send![class!(NSView), alloc];
    let doc: id = msg_send![doc,initWithFrame:area(0.,0.,CONTENT_WIDTH,height)];
    let note = label(doc, area(0., height - ROW, width, ROW), 11., true);
    let _: () = msg_send![note,setStringValue:localized("Lời bài hát này chưa được đồng bộ với nhạc.","These lyrics aren't synced to the song yet.")];
    let dim: id = msg_send![class!(NSColor), secondaryLabelColor];
    let _: () = msg_send![note,setTextColor:dim];
    place(
        doc,
        words,
        area(0., height - ROW - required.height, width, required.height),
    );
    show_document(p, doc, height);
}
unsafe fn show_document(p: &Panel, doc: id, height: f64) {
    let _: () = msg_send![p.scroll,setDocumentView:doc];
    let _: () = msg_send![doc,scrollPoint:NSPoint::new(0.,height-WINDOW)];
    let _: () = msg_send![doc, release];
    let _: () = msg_send![p.scroll,setHidden:NO];
    let _: () = msg_send![p.status,setHidden:YES];
}
unsafe fn render_lines(p: &mut Panel, mut lines: Vec<Line>) {
    if lines.is_empty() {
        let msg = if network() {
            localized("Chưa có lời cho bài này", "No lyrics for this song yet")
        } else {
            localized("Tra trực tuyến đang tắt", "Online lookup is off")
        };
        status(p, msg);
        return;
    }
    lines.truncate(LIMIT);
    fullscreen::document(&lines, p.media);
    if lines[0].at.is_none() {
        plain_document(p, &lines);
        p.lines = lines;
        return;
    }
    let height = (ROW * lines.len() as f64).max(WINDOW);
    let doc: id = msg_send![class!(NSView), alloc];
    let doc: id = msg_send![doc,initWithFrame:area(0.,0.,CONTENT_WIDTH,height)];
    for (i, line) in lines.iter().enumerate() {
        let r = area(0., height - (i + 1) as f64 * ROW, CONTENT_WIDTH - 14., ROW);
        let b: id = msg_send![class!(NSButton),buttonWithTitle:string(&line.words) target:p.media action:sel!(seekLyric:)];
        let _: () = msg_send![b,setBordered:NO];
        let _: () = msg_send![b,setTag:i as isize];
        let _: () = msg_send![b,setAlignment:0isize];
        let font: id = msg_send![class!(NSFont),boldSystemFontOfSize:15f64];
        theme::set_font(b, font);
        place(doc, b, r);
        tint(b, false);
        p.rows.push(b);
    }
    show_document(p, doc, height);
    p.lines = lines;
    sync(p);
}
extern "C" fn ready(_: &Object, _: Sel, value: id) {
    unsafe {
        let ptr: usize = msg_send![value, unsignedIntegerValue];
        let (rev, lines) = *Box::from_raw(ptr as *mut (u64, Vec<Line>));
        if rev != REV.load(Ordering::SeqCst) {
            return;
        }
        PANEL.with_borrow_mut(|p| {
            if let Some(p) = p {
                render_lines(p, lines);
            }
        });
    }
}
extern "C" fn toggle(view: &Object, _: Sel, _: id) {
    unsafe {
        save(DISPLAY, !display());
        paint(view as *const Object as id);
    }
}
extern "C" fn change(view: &Object, _: Sel, item: id) {
    unsafe {
        let on = !network();
        save(ONLINE, on);
        let _: () = msg_send![item,setState:on as isize];
        PANEL.with_borrow_mut(|p| {
            if let Some(p) = p {
                clear(p);
            }
        });
        paint(view as *const Object as id);
    }
}
extern "C" fn seek(view: &Object, _: Sel, item: id) {
    unsafe {
        let index: isize = msg_send![item, tag];
        let t = PANEL.with_borrow(|p| p.as_ref()?.lines.get(index as usize)?.at);
        if let Some(t) = t {
            seek_to(view as *const Object as id, (t - SEEK_LEAD).max(0.));
        }
    }
}
pub(super) unsafe fn register(c: &mut ClassDecl) {
    for (selector, handler) in [
        (
            sel!(toggleLyrics:),
            toggle as extern "C" fn(&Object, Sel, id),
        ),
        (sel!(expandLyrics:), fullscreen::open),
        (sel!(toggleKaraoke:), fullscreen::karaoke::toggle),
        (sel!(karaokeTick:), fullscreen::karaoke::tick),
        (sel!(vocalsReady:), fullscreen::vocals::ready),
        (sel!(downloadVocals:), fullscreen::vocals::download),
        (sel!(vocalChanged:), fullscreen::vocals::change),
        (sel!(toggleVocals:), fullscreen::vocals::change),
        (sel!(vocalGuide:), fullscreen::vocals::change),
        (sel!(vocalSettings:), fullscreen::vocals::settings),
        (sel!(closeLyrics:), fullscreen::close),
        (sel!(fullProgress:), fullscreen::progress),
        (sel!(lyricsResult:), ready),
        (sel!(seekLyric:), seek),
        (sel!(lyricsTick:), tick),
        (sel!(lyricsPreference:), change),
    ] {
        c.add_method(selector, handler);
    }
}

pub(super) unsafe fn update_fullscreen() {
    if fullscreen::opened() {
        LAST.with_borrow(|(s, _)| visible(s));
        resync();
    }
}
