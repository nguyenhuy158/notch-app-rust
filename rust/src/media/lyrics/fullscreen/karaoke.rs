use super::*;
use cocoa::foundation::NSRange;
const EDGE: f64 = 3.;
const UNSUNG: f64 = 0.38;
const SECONDS_PER_CHARACTER: f64 = 0.085;
const LINE_TAIL: f64 = 0.6;
const LAST_GAP: f64 = 6.;
const MIN_SPAN: f64 = 0.3;
const GAP_FRACTION: f64 = 0.92;
const FRAME_TIME: f64 = 1. / 60.;
const COLOR_KEY: &str = "NSColor";
const FONT_KEY: &str = "NSFont";

pub(super) struct Karaoke {
    button: id,
    enabled: bool,
    timer: id,
    starts: Vec<f64>,
    ends: Vec<usize>,
    drawn: Option<u64>,
}
impl Karaoke {
    pub(super) unsafe fn new(root: id, media: id, frame: NSRect) -> Self {
        let b: id = msg_send![class!(NSButton),buttonWithTitle:string("Karaoke") target:media action:sel!(toggleKaraoke:)];
        let _: () = msg_send![b,setImagePosition:2usize];
        place(root, b, frame);
        shortcut(b, "k");
        let k = Self {
            button: b,
            enabled: false,
            timer: nil,
            starts: vec![],
            ends: vec![],
            drawn: None,
        };
        k.label();
        k
    }
    unsafe fn label(&self) {
        let b = self.button;
        let _: () = msg_send![b,setImage:symbol(if self.enabled{"music.mic.circle.fill"}else{"music.mic"},"")];
        let available = !self.starts.is_empty();
        let _: () = msg_send![b,setEnabled:if available{YES}else{NO}];
        let title = if self.enabled {
            localized("Tắt karaoke", "Turn karaoke off")
        } else {
            localized("Bật karaoke", "Turn karaoke on")
        };
        let _: () = msg_send![b,setAccessibilityLabel:title];
        let help = if !available {
            localized(
                "Bài này chưa có lời đồng bộ theo nhạc",
                "This song has no synced lyrics",
            )
        } else if self.enabled {
            localized("Tắt karaoke (K)", "Turn karaoke off (K)")
        } else {
            localized(
                "Tô từng chữ theo nhạc (K)",
                "Highlight the words as they're sung (K)",
            )
        };
        let _: () = msg_send![b,setToolTip:help];
    }
    pub(super) unsafe fn reset(&mut self, lines: &[Line]) {
        self.stop();
        self.starts = lines.iter().filter_map(|l| l.at).collect();
        self.ends.clear();
        self.drawn = None;
        self.label();
    }
    pub(super) unsafe fn stop(&mut self) {
        if self.timer != nil {
            let _: () = msg_send![self.timer, invalidate];
            self.timer = nil;
        }
    }
}
fn duration(start: f64, end: Option<f64>, count: usize) -> f64 {
    let gap = end.map_or(LAST_GAP, |end| end - start);
    (gap * GAP_FRACTION)
        .min(count as f64 * SECONDS_PER_CHARACTER + LINE_TAIL)
        .max(MIN_SPAN)
}
fn frontier(position: f64, start: f64, span: f64, count: usize) -> f64 {
    ((position - start) / span).clamp(0., 1.) * (count as f64 + EDGE)
}
unsafe fn boundaries(title: id) -> Vec<usize> {
    let length: usize = msg_send![title, length];
    let mut end = 0;
    let mut ranges = vec![0];
    while end < length {
        let range: NSRange = msg_send![title,rangeOfComposedCharacterSequenceAtIndex:end];
        end = (range.location + range.length) as usize;
        ranges.push(end);
    }
    ranges
}
unsafe fn color(text: id, start: usize, end: usize, opacity: f64) {
    if end <= start {
        return;
    }
    let white: id = msg_send![class!(NSColor),colorWithWhite:1f64 alpha:opacity];
    let _: () = msg_send![text,addAttribute:string(COLOR_KEY) value:white range:NSRange::new(start as _,(end-start) as _)];
}
pub(super) unsafe fn restore(r: &mut Reader) {
    r.karaoke.stop();
    r.karaoke.ends.clear();
    r.karaoke.drawn = None;
    if r.karaoke.enabled {
        if let Some(row) = r.selected.and_then(|i| r.rows.get(i)).copied() {
            let title: id = msg_send![row, title];
            let _: () = msg_send![row,setTitle:title];
        }
    }
}
pub(super) unsafe fn refresh(r: &mut Reader) {
    let Some((index, row)) = r.selected.and_then(|i| Some((i, *r.rows.get(i)?))) else {
        return;
    };
    let k = &mut r.karaoke;
    if !k.enabled || index >= k.starts.len() {
        return;
    }
    let title: id = msg_send![row, title];
    if k.ends.is_empty() {
        k.ends = boundaries(title);
    }
    let count = k.ends.len() - 1;
    if count == 0 {
        return;
    }
    let (pos, playing) = LAST.with_borrow(|(snap, t)| {
        (
            snap.position
                + if snap.playing {
                    t.elapsed().as_secs_f64()
                } else {
                    0.
                },
            snap.playing,
        )
    });
    let start = k.starts[index];
    let span = duration(start, k.starts.get(index + 1).copied(), count);
    let pos = pos - crate::sound::vocal_delay();
    let lit = frontier(pos, start, span, count);
    if playing && pos < start + span {
        if k.timer == nil {
            k.timer = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:FRAME_TIME target:r.media selector:sel!(karaokeTick:) userInfo:nil repeats:YES];
        }
    } else {
        k.stop();
    }
    let key = (lit * 100.).round() as u64;
    if k.drawn == Some(key) {
        return;
    }
    k.drawn = Some(key);
    let text: id = msg_send![class!(NSMutableAttributedString), alloc];
    let text: id = msg_send![text,initWithString:title];
    let font: id = msg_send![row, font];
    let last = k.ends[count];
    let _: () =
        msg_send![text,addAttribute:string(FONT_KEY) value:font range:NSRange::new(0,last as _)];
    let solid = (lit - EDGE + 1.).floor().clamp(0., count as f64) as usize;
    let edge = lit.ceil().clamp(0., count as f64) as usize;
    color(text, 0, k.ends[solid], 1.);
    for i in solid..edge {
        let fraction = ((lit - i as f64) / EDGE).clamp(0., 1.);
        color(
            text,
            k.ends[i],
            k.ends[i + 1],
            UNSUNG + (1. - UNSUNG) * fraction,
        );
    }
    color(text, k.ends[edge], last, UNSUNG);
    let _: () = msg_send![row,setAttributedTitle:text];
    let _: () = msg_send![text, release];
}
pub(crate) extern "C" fn tick(_: &Object, _: Sel, _: id) {
    unsafe {
        READER.with_borrow_mut(|r| {
            if let Some(r) = r {
                refresh(r);
            }
        })
    }
}
pub(crate) extern "C" fn toggle(_: &Object, _: Sel, _: id) {
    unsafe {
        READER.with_borrow_mut(|r| {
            let Some(r) = r else { return };
            if r.karaoke.starts.is_empty() {
                return;
            }
            restore(r);
            r.karaoke.enabled = !r.karaoke.enabled;
            r.karaoke.label();
            r.vocals.switch(r.karaoke.enabled, r.media);
            refresh(r);
        })
    }
}
#[test]
fn follows_swift_line_timing_and_composed_characters() {
    assert_eq!(duration(4., Some(4.), 12), MIN_SPAN);
    assert_eq!(duration(4., Some(5.), 12), 0.92);
    assert_eq!(frontier(7., 4., 2., 6), 9.);
    assert_eq!(frontier(3., 4., 2., 6), 0.);
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        assert_eq!(boundaries(string("a\u{301}👩‍🚀B")), [0, 2, 7, 8]);
        let _: () = msg_send![pool, drain];
    }
}
