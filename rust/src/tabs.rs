pub(crate) mod order;
use crate::theme::Theme;
use crate::{calendar, media, mirror, sound, system, tray, BODY_HEIGHT, EXPANDED_WIDTH};
use cocoa::base::{id, nil, NO, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
use objc::runtime::{Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::cell::Cell;

const BODY_INSET: f64 = 20.;
const CONTENT_WIDTH: f64 = 580.;
const CONTENT_HEIGHT: f64 = 130.;
const CONTENT_BOTTOM: f64 = 10.;
const MEDIA_WIDTH: f64 = 350.;
const DIVIDER_WIDTH: f64 = 1.;
const HEADER_INSET: f64 = 18.;
const TAB_HEIGHT: f64 = 22.;
const TAB_WIDTH: f64 = 32.;
const TAB_GAP: f64 = 6.;
pub(crate) const PLAYER_TIMER_WIDTH: f64 = 26.;
const PLAYER_TIMER_TOP: f64 = 114.;

const TOOL_SPECS: [(&str, &str, &str); 4] = [
    ("cup.and.saucer", "Giữ máy thức", "Keep awake"),
    ("timer", "Đồng hồ tập trung", "Focus timer"),
    ("moon.zzz", "Hẹn giờ dừng nhạc", "Sleep timer"),
    (
        "gearshape",
        "Cài đặt (chuột phải để lau phím hoặc thoát)",
        "Settings (right-click to clean the keyboard or quit)",
    ),
];
const AWAKE: usize = 0;
const FOCUS: usize = 1;
const SLEEP: usize = 2;
const SETTINGS: usize = 3;

const MIRROR_BODY_HEIGHT: f64 = 190.;
const TAB_SPECS: [(Page, &str, &str, &str); 6] = [
    (
        Page::Music,
        "music.note",
        "Nhạc và lịch",
        "Music and calendar",
    ),
    (Page::Sound, "speaker.wave.2.fill", "Âm thanh", "Sound"),
    (Page::Shelf, "tray.full.fill", "Khay file", "File tray"),
    (Page::Mirror, "camera.fill", "Gương camera", "Camera mirror"),
    (Page::System, "cpu", "Hệ thống", "System"),
    (
        Page::Ai,
        "gauge.with.dots.needle.67percent",
        "Mức dùng AI",
        "AI usage",
    ),
];

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Music,
    Shelf,
    Mirror,
    Sound,
    System,
    Ai,
}

const OPEN_TAB: &str = "openTab";
const LAST_TAB: &str = "last";
impl Page {
    fn key(self) -> &'static str {
        match self {
            Self::Music => "media",
            Self::Shelf => "tray",
            Self::System => "system",
            Self::Ai => "ai",
            Self::Sound => "sound",
            Self::Mirror => "mirror",
        }
    }
}
unsafe fn preferred() -> Option<Page> {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let saved: id = msg_send![defaults,stringForKey:string(OPEN_TAB)];
    if saved == nil {
        return None;
    }
    TAB_SPECS.iter().map(|spec| spec.0).find(|p| {
        let equal: cocoa::base::BOOL = msg_send![saved,isEqualToString:string(p.key())];
        equal == YES
    })
}
pub(crate) unsafe fn apply_open_preference() {
    if let Some(page) = preferred().filter(|p| *p != Page::Ai || crate::usage::embedded::enabled())
    {
        SELECTED.set(page);
    }
}
pub(crate) unsafe fn fill_open_tabs(popup: id) {
    let _: () = msg_send![popup,addItemWithTitle:crate::language::localized("Tab dùng lần trước","Last used tab")];
    for (_, _, vi, en) in TAB_SPECS {
        let _: () = msg_send![popup,addItemWithTitle:crate::language::localized(vi,en)];
    }
    let index = preferred()
        .and_then(|p| TAB_SPECS.iter().position(|s| s.0 == p))
        .map_or(0, |position| position + 1);
    let _: () = msg_send![popup,selectItemAtIndex:index as isize];
}
pub(crate) extern "C" fn pick_open_tab(sender: &Object, _: Sel, _: id) {
    unsafe {
        let index: isize = msg_send![sender, indexOfSelectedItem];
        let key = if index == 0 {
            LAST_TAB
        } else if let Some(entry) = index.checked_sub(1).and_then(|i| TAB_SPECS.get(i as usize)) {
            entry.0.key()
        } else {
            return;
        };
        let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
        let _: () = msg_send![defaults,setObject:string(key) forKey:string(OPEN_TAB)];
    }
}
pub fn body_height() -> f64 {
    if SELECTED.get() == Page::Mirror {
        MIRROR_BODY_HEIGHT
    } else {
        BODY_HEIGHT
    }
}

#[derive(Clone, Copy)]
struct Tabs {
    container: id,
    media: id,
    calendar: id,
    divider: id,
    tray: id,
    mirror: id,
    sound: id,
    system: id,
    ai: id,
    notch_height: f64,
    tools: [id; TOOL_SPECS.len()],
    buttons: [id; TAB_SPECS.len()],
    swash: id,
}

thread_local! {
    static TABS: Cell<Option<Tabs>> = const { Cell::new(None) };
    static SELECTED: Cell<Page> = const { Cell::new(Page::Music) };
}

unsafe fn place(parent: id, child: id, x: f64, y: f64, width: f64, height: f64) {
    let rect = NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
    let _: () = msg_send![child, setFrame:rect];
    let _: () = msg_send![parent, addSubview:child];
}

unsafe fn color(alpha: f64) -> id {
    msg_send![class!(NSColor), colorWithWhite:1.0_f64 alpha:alpha]
}

unsafe fn string(value: &str) -> id {
    let s = NSString::alloc(nil).init_str(value);
    msg_send![s, autorelease]
}

unsafe fn system_image(symbol: &str) -> id {
    msg_send![class!(NSImage),imageWithSystemSymbolName:string(symbol) accessibilityDescription:nil]
}

const GLYPH_SIZE: f64 = 16.;
const CASSETTE_TRAVEL: f64 = 1.5;
const PIXEL_STROKE: f64 = 2.;
const KEY_RADIUS: f64 = 3.;
const PIXEL_PINK: [f64; 3] = [1., 0.43, 0.66];
const PIXEL_DIM: [f64; 3] = [0.42, 0.37, 0.65];
const CASSETTE_INK: [f64; 3] = [0.17, 0.15, 0.13];
const CASSETTE_LABEL: [f64; 3] = [0.94, 0.89, 0.80];
const CASSETTE_BAND: [f64; 3] = [1., 0.54, 0.36];
const KEY_UP: [f64; 3] = [0.91, 0.86, 0.76];
const KEY_DOWN: [f64; 3] = [0.79, 0.71, 0.56];
const KEY_EDGE: [f64; 3] = [0.48, 0.42, 0.32];
const STAR_CREAM: [f64; 3] = [0.97, 0.906, 0.69];
const STAR_INK: [f64; 3] = [0.043, 0.078, 0.2];
const STAR_YELLOW: [f64; 3] = [0.949, 0.757, 0.306];
const BERET_ACCENT: [f64; 3] = [0.53, 0.75, 0.93];
const BERET_SAGE: [f64; 3] = [0.75, 0.82, 0.69];
const AWAKE_AMBER: [f64; 3] = [1., 0.72, 0.3];
const SWASH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="44" viewBox="0 0 32 22"><defs><linearGradient id="p" x2=".8" y2="1"><stop stop-color="#ffdc81"/><stop offset=".48" stop-color="#f2c14e"/><stop offset="1" stop-color="#d99a2b"/></linearGradient></defs><path d="M2 10Q2 4 7 3L10 2.6 12 3 16 2 20 2.5 24 2Q31 3 31 10L30.5 12 31 13Q30 19 25 19L22 20 20 19.6 14 20.4 12 20 8 20Q2 20 1.4 14Z" fill="url(#p)"/><g stroke-width="1.4" fill="none" opacity=".75" stroke-linecap="round"><path d="M6 7Q15 9 23 6M17 10Q24 12 29 9" stroke="#d99a2b"/><path d="M9 15Q19 17 28 14M4 12Q9 14 14 11" stroke="#ffe69c"/></g></svg>"##;

fn pixel_rows(symbol: &str) -> Option<&'static [&'static str]> {
    Some(match symbol {
        "music.note" => &["...11", "..111", "..1.1", "..1..", "111..", "111.."],
        "tray.full.fill" => &["11111", "1...1", "11111", "1...1", "11111"],
        "camera.fill" => &[".111.", "11111", "1...1", "1.1.1", "1...1", "11111"],
        "speaker.wave.2.fill" => &["..1.1", ".11..", "111.1", ".11..", "..1.1"],
        "cpu" => &["1.1.1", "11111", "1...1", "11111", "1.1.1"],
        _ => return None,
    })
}

macro_rules! beret_svg {
    ($file:literal) => {
        include_bytes!(concat!("../../Resources/Beret/Icons/", $file, ".svg")).as_slice()
    };
}

unsafe fn svg(bytes: &[u8], size: NSSize, template: bool) -> id {
    let data: id = msg_send![class!(NSData),dataWithBytes:bytes.as_ptr() length:bytes.len()];
    let image: id = msg_send![class!(NSImage), alloc];
    let image: id = msg_send![image,initWithData:data];
    let _: () = msg_send![image,setSize:size];
    let _: () = msg_send![image,setTemplate:if template { YES } else { NO }];
    msg_send![image, autorelease]
}

pub(crate) unsafe fn themed_image(theme: Theme, symbol: &'static str) -> id {
    thread_local! { static CACHE: Cell<id> = const { Cell::new(nil) }; }
    let cache = CACHE.get();
    let cache = if cache == nil {
        let initialized: id = msg_send![class!(NSCache), new];
        CACHE.set(initialized);
        initialized
    } else {
        cache
    };
    let key = string(&format!("{theme:?}.{symbol}"));
    let cached: id = msg_send![cache,objectForKey:key];
    if cached != nil {
        return cached;
    }
    let image = render_image(theme, symbol);
    if image != nil {
        let _: () = msg_send![cache,setObject:image forKey:key];
    }
    image
}

unsafe fn render_image(theme: Theme, symbol: &'static str) -> id {
    let size = NSSize::new(GLYPH_SIZE, GLYPH_SIZE);
    if theme == Theme::Beret {
        let bytes = match symbol {
            "music.note" => beret_svg!("music"),
            "speaker.wave.2.fill" => beret_svg!("sound"),
            "tray.full.fill" => beret_svg!("tray"),
            "camera.fill" => beret_svg!("camera"),
            "cpu" => beret_svg!("system"),
            "gearshape" => beret_svg!("settings"),
            "moon.zzz" => beret_svg!("sleep"),
            "timer" => beret_svg!("timer"),
            "cup.and.saucer" => beret_svg!("coffee"),
            "cup.and.saucer.fill" => beret_svg!("coffee-hot"),
            "backward.fill" => beret_svg!("previous"),
            "forward.fill" => beret_svg!("next"),
            "play.fill" => beret_svg!("play"),
            "pause.fill" => beret_svg!("pause"),
            "repeat" => beret_svg!("repeat"),
            "repeat.1" => beret_svg!("repeat-one"),
            "shuffle" => beret_svg!("shuffle"),
            _ => return system_image(symbol),
        };
        return svg(bytes, size, false);
    }
    if theme == Theme::Pixel {
        if let Some(rows) = pixel_rows(symbol) {
            let width = rows[0].len();
            let height = rows.len();
            let mut glyph = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"><path d=""#
            );
            for (y, row) in rows.iter().enumerate() {
                for (x, _) in row.bytes().enumerate().filter(|(_, b)| *b == b'1') {
                    use std::fmt::Write;
                    let _ = write!(glyph, "M{x} {y}h1v1h-1z");
                }
            }
            glyph.push_str(r#""/></svg>"#);
            const PIXEL_CELL: f64 = 2.;
            return svg(
                glyph.as_bytes(),
                NSSize::new(width as f64 * PIXEL_CELL, height as f64 * PIXEL_CELL),
                true,
            );
        }
    }
    if theme == Theme::VanGogh {
        let path = match symbol {
            "music.note" => {
                r#"<path d="M7.4 11V2.4Q11.6 3.6 12.6 7.6"/><ellipse cx="5" cy="11.5" rx="2.7" ry="2.1" fill="black" stroke="none" transform="rotate(-20 5 11.5)"/>"#
            }
            "tray.full.fill" => {
                r#"<path d="M2 6.2H14L12.3 13.6H3.7ZM4.2 6.2Q8 -.8 11.8 6.2M2.9 8.8Q8 9.9 13.1 8.8M3.4 11.2Q8 12.3 12.6 11.2M6.2 6.2L6.6 13.6M9.8 6.2L9.4 13.6"/>"#
            }
            "camera.fill" => {
                r#"<rect x="2.6" y="2" width="10.8" height="7.6" rx="1"/><path d="M5 9.6L3 14.6M11 9.6L13 14.6M8 9.6V14.6M5.4 7Q6.4 4.4 8.2 5.6T10.8 5.2"/>"#
            }
            _ => return system_image(symbol),
        };
        let glyph = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="15"><defs><g id="brush" stroke="black" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.9" fill="none">{path}</g></defs><use href="#brush" opacity=".35" transform="translate(.6 .5)"/><use href="#brush"/></svg>"##
        );
        return svg(glyph.as_bytes(), size, true);
    }
    system_image(symbol)
}

unsafe fn rgb([r, g, b]: [f64; 3], alpha: f64) -> id {
    msg_send![class!(NSColor),colorWithSRGBRed:r green:g blue:b alpha:alpha]
}

pub(crate) unsafe fn tool_tint(theme: Theme, active: bool) -> id {
    if active {
        return rgb(
            match theme {
                Theme::Standard => AWAKE_AMBER,
                Theme::Pixel => PIXEL_PINK,
                Theme::Cassette => CASSETTE_BAND,
                Theme::VanGogh => STAR_YELLOW,
                Theme::Beret => BERET_SAGE,
            },
            1.,
        );
    }
    match theme {
        Theme::Cassette => rgb(CASSETTE_LABEL, 0.60),
        Theme::VanGogh => rgb(STAR_CREAM, 0.70),
        _ => color(0.50),
    }
}

pub(crate) fn pet_header() -> id {
    TABS.get().map_or(nil, |t| t.container)
}
pub(crate) fn tool_baseline() -> f64 {
    TABS.get().map_or(BODY_HEIGHT, |t| {
        body_height() + (t.notch_height / crate::theme::expanded_size().scale() - TAB_HEIGHT) / 2.
    })
}
pub(crate) unsafe fn open_ai(anchor: id) -> bool {
    if !crate::usage::embedded::enabled() {
        return false;
    }
    if let (Some(t), Some((v, _))) = (TABS.get(), crate::WING.get()) {
        let panel: id = msg_send![anchor, window];
        if panel != nil {
            let screen: id = msg_send![panel, screen];
            select_on(&*v, t, Page::Ai, screen)
        } else {
            select(&*v, t, Page::Ai)
        }
        return true;
    }
    false
}
pub(crate) unsafe fn ai_setting_changed() {
    if crate::usage::embedded::enabled() {
        crate::usage::popover::close();
    }
    if !crate::usage::embedded::enabled() && SELECTED.get() == Page::Ai {
        if let Some(t) = TABS.get() {
            leave(t);
            SELECTED.set(Page::Music);
            if !is_collapsed() {
                reveal(t);
            }
        }
    }
    refresh_theme();
}
pub(crate) unsafe fn open_action_lyrics() {
    if let (Some(t), Some((v, _))) = (TABS.get(), crate::WING.get()) {
        select(&*v, t, Page::Music);
        let _: () = msg_send![t.media,toggleLyrics:nil];
    }
}
pub(crate) unsafe fn refresh_accent(){
    if let Some(t)=TABS.get(){
        if SELECTED.get()==Page::Music && !is_collapsed() && crate::theme::current()==Theme::Standard {
            crate::media::refresh_accent(t.media);
        }
    }
}
pub unsafe fn refresh_theme() {
    let Some(tabs) = TABS.get() else {
        return;
    };
    let theme = crate::theme::current();
    let page = SELECTED.get();
    crate::usage::embedded::draw();
    if page == Page::Shelf {
        tray::restyle(tabs.tray);
    }
    if page == Page::Music {
        media::restyle(tabs.media);
    } else if page == Page::Mirror {
        mirror::restyle(tabs.mirror);
    }
    let clear: id = msg_send![class!(NSColor), clearColor];
    let scale = crate::theme::expanded_size().scale();
    let height = body_height();
    let _: () = msg_send![tabs.container,setFrameSize:NSSize::new(EXPANDED_WIDTH*scale,height*scale+tabs.notch_height)];
    let _: () = msg_send![tabs.container,setBoundsSize:NSSize::new(EXPANDED_WIDTH,height+tabs.notch_height/scale)];
    let baseline = height + (tabs.notch_height / scale - TAB_HEIGHT) / 2.;
    crate::live::layout(baseline, height);
    crate::chirp::layout(height);
    crate::projects::layout(height);
    let ai_enabled = crate::usage::embedded::enabled();
    let mut slot = 0;
    for index in order::current() {
        let (tab, symbol, _, _) = &TAB_SPECS[index];
        let button = tabs.buttons[index];
        let hidden = *tab == Page::Ai && !ai_enabled;
        let _: () = msg_send![button,setHidden:if hidden{YES}else{NO}];
        if hidden {
            continue;
        }
        let selected = *tab == page;
        let normal = color(if selected { 0.95 } else { 0.45 });
        let (tint, fill, edge, stroke, radius) = match theme {
            Theme::Standard => (
                normal,
                color(if selected { 0.14 } else { 0. }),
                clear,
                0.,
                TAB_HEIGHT / 2.,
            ),
            Theme::Beret => (
                normal,
                rgb(BERET_ACCENT, if selected { 0.18 } else { 0. }),
                clear,
                0.,
                TAB_HEIGHT / 2.,
            ),
            Theme::Cassette => (
                rgb(CASSETTE_INK, 1.),
                rgb(if selected { KEY_DOWN } else { KEY_UP }, 1.),
                rgb(KEY_EDGE, 1.),
                1.,
                KEY_RADIUS,
            ),
            Theme::Pixel => (
                normal,
                if selected { rgb(PIXEL_PINK, 1.) } else { clear },
                rgb(if selected { PIXEL_PINK } else { PIXEL_DIM }, 1.),
                PIXEL_STROKE,
                0.,
            ),
            Theme::VanGogh => (
                rgb(if selected { STAR_INK } else { STAR_CREAM }, 1.),
                clear,
                clear,
                0.,
                0.,
            ),
        };
        const LIVE_TAB_WIDTH: f64 = 24.;
        let (w, gap) = if crate::live::active() {
            (if ai_enabled { 20. } else { LIVE_TAB_WIDTH }, 0.)
        } else {
            (
                if ai_enabled { 29. } else { TAB_WIDTH },
                if ai_enabled { 2. } else { TAB_GAP },
            )
        };
        let tab_x = HEADER_INSET + (w + gap) * slot as f64;
        slot += 1;
        let _: () = msg_send![button,setFrameSize:NSSize::new(w,TAB_HEIGHT)];
        let y = if theme == Theme::Cassette && selected {
            baseline - CASSETTE_TRAVEL
        } else {
            baseline
        };
        let _: () = msg_send![button,setFrameOrigin:NSPoint::new(tab_x,y)];
        let _: () = msg_send![button,setImage:themed_image(theme,symbol)];
        let _: () = msg_send![button,setAccessibilitySelected:if selected{YES}else{NO}];
        let _: () = msg_send![button,setContentTintColor:tint];
        let layer: id = msg_send![button, layer];
        let background: id = msg_send![fill, CGColor];
        let border: id = msg_send![edge, CGColor];
        let _: () = msg_send![layer,setBackgroundColor:background];
        let _: () = msg_send![layer,setBorderColor:border];
        let _: () = msg_send![layer,setBorderWidth:stroke];
        let _: () = msg_send![layer,setCornerRadius:radius];
        if selected {
            let _: () = msg_send![tabs.swash,setFrameOrigin:NSPoint::new(tab_x,y)];
        }
    }
    let _: () = msg_send![tabs.swash,setHidden:if theme==Theme::VanGogh {NO}else{YES}];
    for ((symbol, _, _), button) in TOOL_SPECS.iter().zip(tabs.tools) {
        let _: () = msg_send![button,setImage:themed_image(theme,symbol)];
        let _: () = msg_send![button,setContentTintColor:tool_tint(theme,false)];
    }
    for (index, button) in tabs.tools.into_iter().enumerate() {
        let music_only = index == SLEEP
            && (page != Page::Music
                || crate::chirp::opened()
                || crate::projects::opened()
                || crate::live::opened());
        let _: () = msg_send![button, setHidden:if music_only {YES} else {NO}];
        let rect: NSRect = msg_send![button, frame];
        let y = if index == SLEEP {
            if theme == Theme::Cassette {
                CONTENT_BOTTOM + 36.
            } else {
                CONTENT_BOTTOM + PLAYER_TIMER_TOP - TAB_HEIGHT
            }
        } else {
            baseline
        };
        let _: () = msg_send![button,setFrameOrigin:NSPoint::new(rect.origin.x,y)];
    }
    refresh_awake_button();
    for i in [FOCUS, AWAKE] {
        let _: () = msg_send![tabs.tools[i],setHidden:YES];
    }
    crate::actions::refresh();
}

unsafe fn install_settings_menu(gear: id, view: id) {
    let menu: id = msg_send![class!(NSMenu), new];
    let settings = crate::language::localized("Cài đặt…", "Settings…");
    let item: id =
        msg_send![menu,addItemWithTitle:settings action:sel!(openTool:) keyEquivalent:string("")];
    let _: () = msg_send![item,setTarget:view];
    let _: () = msg_send![item,setImage:system_image("gearshape")];
    crate::keyboard::add_menu_item(menu);
    crate::premium::add_menu_item(menu);
    crate::privacy::add_menu(menu);
    crate::pr_watch::menu(menu);
    crate::vietqr::add_menu_item(menu);
    crate::portal::menu(menu);
    crate::welcome::add_menu(menu);
    crate::update::add_menu(menu);
    let title = crate::language::localized("Mở khóa bằng sinh trắc học…", "Biometric unlock…");
    let item: id = msg_send![menu,addItemWithTitle:title action:sel!(showBiometrics:) keyEquivalent:string("")];
    let _: () = msg_send![item,setTarget:view];
    crate::chirp::menu(menu);
    let sep: id = msg_send![class!(NSMenuItem), separatorItem];
    let _: () = msg_send![menu,addItem:sep];
    let quit = crate::language::localized("Thoát Notch", "Quit Notch");
    let item: id =
        msg_send![menu,addItemWithTitle:quit action:sel!(terminate:) keyEquivalent:string("")];
    let app: id = msg_send![class!(NSApplication), sharedApplication];
    let _: () = msg_send![item,setTarget:app];
    let _: () = msg_send![item,setImage:system_image("power")];
    let _: () = msg_send![gear,setMenu:menu];
    let _: () = msg_send![menu, release];
}

pub(crate) unsafe fn live_changed(restore: bool) {
    if is_collapsed() {
        return;
    }
    let Some(t) = TABS.get() else { return };
    if restore {
        reveal(t);
        return;
    }
    if crate::live::opened() || crate::chirp::opened() || crate::projects::opened() {
        for v in [
            t.media, t.calendar, t.divider, t.tray, t.mirror, t.sound, t.system, t.ai,
        ] {
            let hidden: cocoa::base::BOOL = msg_send![v, isHidden];
            if hidden == NO {
                leave(t);
                break;
            }
        }
        for v in [
            t.media, t.calendar, t.divider, t.tray, t.mirror, t.sound, t.system, t.ai,
        ] {
            let _: () = msg_send![v,setHidden:YES];
        }
    }
    refresh_theme()
}
unsafe fn reveal(t: Tabs) {
    let selected_page = SELECTED.get();
    for (page, view) in [
        (Page::Music, t.media),
        (Page::Music, t.calendar),
        (Page::Music, t.divider),
        (Page::Shelf, t.tray),
        (Page::Mirror, t.mirror),
        (Page::Sound, t.sound),
        (Page::System, t.system),
        (Page::Ai, t.ai),
    ] {
        let _: () = msg_send![view,setHidden:if page == selected_page {NO} else {YES}];
    }
    refresh_theme();
    match selected_page {
        Page::Music => {
            media::refresh(t.media);
            calendar::refresh(t.calendar)
        }
        Page::Shelf => tray::refresh(t.tray),
        Page::Mirror => mirror::refresh(t.mirror, t.calendar),
        Page::Sound => sound::refresh(t.sound),
        Page::System => system::refresh(t.system),
        Page::Ai => crate::usage::embedded::show(t.ai),
    }
}

unsafe fn leave(t: Tabs) {
    match SELECTED.get() {
        Page::Music => media::hide(t.media),
        Page::Mirror => mirror::hide(t.mirror),
        Page::Sound => sound::hide(t.sound),
        Page::System => system::hide(t.system),
        Page::Ai => crate::usage::embedded::hide(),
        _ => (),
    }
}

unsafe fn select(view: &Object, t: Tabs, page: Page) {
    let panel: id = msg_send![view, window];
    let screen: id = msg_send![panel, screen];
    select_on(view, t, page, screen);
}

pub(crate) unsafe fn reveal_drag_shelf(view: &Object, screen: id) {
    if let Some(t) = TABS.get() {
        select_on(view, t, Page::Shelf, screen);
    }
}

unsafe fn select_on(view: &Object, t: Tabs, page: Page, screen: id) {
    crate::live::close();
    crate::chirp::close();
    crate::projects::close();
    if page != SELECTED.get() {
        leave(t);
        SELECTED.set(page);
    }
    let hidden: cocoa::base::BOOL = msg_send![t.container, isHidden];
    crate::resize_selected_on(view, true, screen);
    if hidden == NO {
        reveal(t);
    }
}

pub extern "C" fn switch_tab(view: &Object, _: Sel, sender: id) {
    if let Some(t) = TABS.get() {
        if let Some(index) = t.buttons.iter().position(|button| *button == sender) {
            unsafe {
                select(view, t, TAB_SPECS[index].0);
            }
        }
    }
}

pub(crate) unsafe fn refresh_language() {
    let Some(t) = TABS.get() else { return };
    let gear = t.tools[SETTINGS];
    let owner: id = msg_send![gear,target];
    install_settings_menu(gear,owner);
    crate::media::refresh_language(t.media);
    crate::chirp::draw();
    crate::projects::draw();
    if !is_collapsed()
        && !crate::live::opened()
        && !crate::chirp::opened()
        && !crate::projects::opened()
    {
        match SELECTED.get() {
            Page::Music => {
                let hidden: cocoa::base::BOOL = msg_send![t.calendar,isHiddenOrHasHiddenAncestor];
                if hidden == NO {crate::calendar::refresh(t.calendar);}
            }
            Page::Shelf => crate::tray::refresh(t.tray),
            Page::Mirror => crate::mirror::refresh_language(t.mirror,t.calendar),
            Page::Sound => crate::sound::refresh(t.sound),
            Page::System => (),
            Page::Ai => crate::usage::embedded::draw(),
        }
    }
    for ((_, _, vi, en), button) in TAB_SPECS.iter().zip(t.buttons) {
        let label = crate::language::localized(vi, en);
        let _: () = msg_send![button,setToolTip:label];
        let _: () = msg_send![button,setAccessibilityLabel:label];
    }
    for ((_, vi, en), button) in TOOL_SPECS.iter().zip(t.tools) {
        let label = crate::language::localized(vi, en);
        let _: () = msg_send![button,setToolTip:label];
        let _: () = msg_send![button,setAccessibilityLabel:label];
    }
    refresh_awake_button();
}

pub fn refresh_awake_button() {
    let Some(tabs) = TABS.get() else { return };
    unsafe {
        let button = tabs.tools[AWAKE];
        let active = crate::awake::active();
        let theme = crate::theme::current();
        let tint = tool_tint(theme, active);
        if theme == Theme::Beret {
            let symbol = if active {
                "cup.and.saucer.fill"
            } else {
                TOOL_SPECS[AWAKE].0
            };
            let image = themed_image(theme, symbol);
            let _: () = msg_send![button,setImage:image];
        }
        let _: () = msg_send![button,setContentTintColor:tint];
        let title = if active {
            let status = crate::awake::status();
            crate::language::localized(&status, &status)
        } else {
            crate::language::localized(TOOL_SPECS[AWAKE].1, TOOL_SPECS[AWAKE].2)
        };
        let _: () = msg_send![button,setToolTip:title];
    }
}

pub extern "C" fn open_focus(_: &Object, _: Sel, sender: id) {
    unsafe { pop_menu(crate::focus::menu(), sender) }
}

unsafe fn pop_menu(menu: id, sender: id) {
    let _: cocoa::base::BOOL =
        msg_send![menu, popUpMenuPositioningItem:nil atLocation:NSPoint::new(0.,0.) inView:sender];
}

pub extern "C" fn open_tool(_: &Object, _: Sel, sender: id) {
    let Some(tabs) = TABS.get() else { return };
    unsafe {
        let gear = tabs.tools[SETTINGS];
        let context: id = msg_send![gear, menu];
        let command: id = msg_send![context,itemAtIndex:0isize];
        if sender == gear || sender == command {
            crate::appearance::show();
            return;
        }
        let menu = match tabs.tools.iter().position(|button| *button == sender) {
            Some(AWAKE) => crate::awake::menu(),
            Some(FOCUS) => crate::focus::menu(),
            Some(SLEEP) => crate::sleep::menu(),
            _ => return,
        };
        pop_menu(menu, sender);
    }
}

pub(crate) unsafe fn refresh_visible_shelf() {
    if let Some(tabs) = TABS
        .get()
        .filter(|_| SELECTED.get() == Page::Shelf && !is_collapsed())
    {
        tray::refresh(tabs.tray);
    }
}

pub(crate) fn calendar_view() -> id {
    TABS.get().map_or(nil, |t| t.calendar)
}
pub unsafe fn visible_calendar() -> Option<id> {
    TABS.get()
        .filter(|_| SELECTED.get() == Page::Music && !is_collapsed())
        .map(|tabs| tabs.calendar)
}

pub fn set_notch_height(height: f64) {
    if let Some(mut t) = TABS.get() {
        t.notch_height = height;
        TABS.set(Some(t));
    }
}
pub unsafe fn is_collapsed() -> bool {
    TABS.get().is_none_or(|tabs| {
        let hidden: cocoa::base::BOOL = msg_send![tabs.container, isHidden];
        hidden == YES
    })
}

pub unsafe fn show(expanded: bool) {
    if let Some(t) = TABS.get() {
        let was_hidden: cocoa::base::BOOL = msg_send![t.container, isHidden];
        let _: () = msg_send![t.container,setHidden:if expanded {NO} else {YES}];
        if expanded && was_hidden == YES {
            reveal(t)
        } else if !expanded && was_hidden == NO {
            crate::live::close();
            crate::chirp::close();
            crate::projects::close();
            leave(t);
            crate::keyboard::repost();
        }
        crate::actions::refresh();
    }
}

pub extern "C" fn drag_enter(view: &Object, _: Sel, sender: id) -> usize {
    TABS.get().map_or(0, |t| unsafe {
        let board: id = msg_send![sender, draggingPasteboard];
        if (is_collapsed() || SELECTED.get() != Page::Shelf || crate::projects::opened())
            && crate::projects::board_has_folders(board)
        {
            return 1;
        }
        let operation: usize = msg_send![t.tray, draggingEntered:sender];
        if operation != 0 {
            select(view, t, Page::Shelf);
        }
        operation
    })
}

pub extern "C" fn drag_exit(_: &Object, _: Sel, _: id) {
    if let Some(t) = TABS.get() {
        unsafe {
            tray::set_target(t.tray, false);
        }
    }
}

pub extern "C" fn drop_files(_: &Object, _: Sel, sender: id) -> cocoa::base::BOOL {
    TABS.get().map_or(NO, |t| unsafe {
        let board: id = msg_send![sender, draggingPasteboard];
        if (is_collapsed() || SELECTED.get() != Page::Shelf || crate::projects::opened())
            && crate::projects::board_has_folders(board)
            && crate::projects::drop_from(board)
        {
            return YES;
        }
        msg_send![t.tray, performDragOperation:sender]
    })
}

pub unsafe fn install(view: id, notch_height: f64) {
    let _: () = msg_send![view,registerForDraggedTypes:tray::registered_types()];
    let container: id = msg_send![class!(NSView), new];
    place(
        view,
        container,
        0.,
        0.,
        EXPANDED_WIDTH,
        BODY_HEIGHT + notch_height,
    );
    let music = media::make();
    let dates = calendar::make();
    let shelf = tray::make();
    let divider: id = msg_send![class!(NSView), new];
    place(
        container,
        music,
        BODY_INSET,
        CONTENT_BOTTOM,
        MEDIA_WIDTH,
        CONTENT_HEIGHT,
    );
    place(
        container,
        divider,
        BODY_INSET + MEDIA_WIDTH,
        CONTENT_BOTTOM,
        DIVIDER_WIDTH,
        CONTENT_HEIGHT,
    );
    let _: () = msg_send![divider,setWantsLayer:YES];
    let layer: id = msg_send![divider, layer];
    let fill: id = msg_send![color(0.08), CGColor];
    let _: () = msg_send![layer,setBackgroundColor:fill];
    place(
        container,
        dates,
        BODY_INSET + MEDIA_WIDTH + DIVIDER_WIDTH,
        CONTENT_BOTTOM,
        CONTENT_WIDTH - MEDIA_WIDTH - DIVIDER_WIDTH,
        CONTENT_HEIGHT,
    );
    place(
        container,
        shelf,
        BODY_INSET,
        CONTENT_BOTTOM,
        CONTENT_WIDTH,
        CONTENT_HEIGHT,
    );
    let mirror = mirror::make();
    let sound = sound::make();
    let system = system::make();
    let ai: id = msg_send![class!(NSView), new];
    for (child, height) in [
        (mirror, CONTENT_HEIGHT + MIRROR_BODY_HEIGHT - BODY_HEIGHT),
        (sound, CONTENT_HEIGHT),
        (system, CONTENT_HEIGHT),
        (ai, CONTENT_HEIGHT),
    ] {
        place(
            container,
            child,
            BODY_INSET,
            CONTENT_BOTTOM,
            CONTENT_WIDTH,
            height,
        );
    }
    let swash: id = msg_send![class!(NSImageView), new];
    let _: () = msg_send![swash,setImage:svg(SWASH,NSSize::new(TAB_WIDTH,TAB_HEIGHT),false)];
    place(container, swash, 0., 0., TAB_WIDTH, TAB_HEIGHT);
    let _: () = msg_send![swash, release];
    let mut buttons = [nil; TAB_SPECS.len()];
    for (i, (_, symbol, vi, en)) in TAB_SPECS.into_iter().enumerate() {
        let title = crate::language::localized(vi, en);
        let image = system_image(symbol);
        let button: id =
            msg_send![class!(NSButton),buttonWithImage:image target:view action:sel!(switchTab:)];
        let _: () = msg_send![button,setBordered:NO];
        let _: () = msg_send![button,setToolTip:title];
        let _: () = msg_send![button,setWantsLayer:YES];
        let layer: id = msg_send![button, layer];
        let _: () = msg_send![layer,setCornerRadius:TAB_HEIGHT/2.];
        place(
            container,
            button,
            HEADER_INSET + (TAB_WIDTH + TAB_GAP) * i as f64,
            BODY_HEIGHT + (notch_height - TAB_HEIGHT) / 2.,
            TAB_WIDTH,
            TAB_HEIGHT,
        );
        buttons[i] = button;
    }
    let mut tools = [nil; TOOL_SPECS.len()];
    for (index, (symbol, vi, en)) in TOOL_SPECS.into_iter().enumerate() {
        let title = crate::language::localized(vi, en);
        let name = NSString::alloc(nil).init_str(symbol);
        let image: id = msg_send![class!(NSImage),imageWithSystemSymbolName:name accessibilityDescription:title];
        let _: () = msg_send![name, release];
        let button: id =
            msg_send![class!(NSButton), buttonWithImage:image target:view action:sel!(openTool:)];
        let _: () = msg_send![button,setBordered:NO];
        let _: () = msg_send![button,setToolTip:title];
        let _: () = msg_send![button,setAccessibilityLabel:title];
        let x = if index == SLEEP {
            BODY_INSET + MEDIA_WIDTH - TAB_WIDTH
        } else {
            let slot = if index == SETTINGS { 0 } else { index + 1 };
            EXPANDED_WIDTH - HEADER_INSET - TAB_WIDTH - slot as f64 * (TAB_WIDTH + TAB_GAP)
        };
        place(container, button, x, BODY_HEIGHT, TAB_WIDTH, TAB_HEIGHT);
        if index == SETTINGS {
            install_settings_menu(button, view);
        }
        tools[index] = button;
    }
    crate::live::install(container);
    crate::chirp::install(container);
    crate::projects::install(container);
    TABS.set(Some(Tabs {
        tools,
        container,
        media: music,
        calendar: dates,
        divider,
        tray: shelf,
        mirror,
        sound,
        system,
        ai,
        notch_height,
        buttons,
        swash,
    }));
    crate::actions::install(view, container);
    refresh_theme();
    show(false);
}
