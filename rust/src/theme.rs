use crate::language::localized;
use cocoa::base::{id, nil};
use cocoa::foundation::NSString;
use objc::{class, msg_send, sel, sel_impl};
use std::cell::Cell;
use std::ffi::{c_void, CStr};
use std::ptr;

const PREFERENCE: &str = "theme";
const FAMILY_PIXEL: &str = "VT323-Regular";
const FAMILY_BERET: &str = "PatrickHandSC-Regular";
const FONT_RESOURCES: [&str; 2] = [FAMILY_PIXEL, FAMILY_BERET];
const SIZE_PREFERENCE: &str = "expandedSize";
const FONT_EXTENSION: &str = "ttf";
const PROCESS_SCOPE: u32 = 1;
const RETAIN_NONATOMIC: usize = 1;
static ORIGINAL_FONT: u8 = 0;

#[link(name = "CoreText", kind = "framework")]
extern "C" {
    fn CTFontManagerRegisterFontsForURL(url: id, scope: u32, error: *mut id) -> bool;
}
extern "C" {
    static NSFontDescriptorSystemDesignSerif: id;
    fn objc_setAssociatedObject(object: id, key: *const c_void, value: id, policy: usize);
    fn objc_getAssociatedObject(object: id, key: *const c_void) -> id;
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Theme {
    Standard,
    Pixel,
    Cassette,
    VanGogh,
    Beret,
}
impl Theme {
    pub const SELECTABLE: [Self; 4] = [Self::Standard, Self::Pixel, Self::Cassette, Self::Beret];
    fn key(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Pixel => "pixel",
            Self::Cassette => "cassette",
            Self::VanGogh => "vangogh",
            Self::Beret => "beret",
        }
    }
    fn parse(key: &str) -> Self {
        Self::SELECTABLE
            .into_iter()
            .chain([Self::VanGogh])
            .find(|theme| theme.key() == key)
            .unwrap_or(Self::Standard)
    }
    pub unsafe fn title(self) -> id {
        match self {
            Self::Standard => localized("Mặc định", "Default"),
            Self::Pixel => string("Pixel 8-bit"),
            Self::Cassette => string("Cassette"),
            Self::VanGogh => string("Van Gogh"),
            Self::Beret => string("Béret"),
        }
    }
}
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ExpandedSize {
    Compact,
    Regular,
    Large,
}
impl ExpandedSize {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Regular, Self::Large];
    fn key(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Regular => "regular",
            Self::Large => "large",
        }
    }
    pub fn scale(self) -> f64 {
        match self {
            Self::Compact => 0.88,
            Self::Regular => 1.,
            Self::Large => 1.15,
        }
    }
    pub unsafe fn title(self) -> id {
        match self {
            Self::Compact => localized("Gọn", "Compact"),
            Self::Regular => localized("Vừa", "Regular"),
            Self::Large => localized("Rộng", "Large"),
        }
    }
}
pub fn expanded_size() -> ExpandedSize {
    SIZE.get()
}
pub unsafe fn select_size(size: ExpandedSize) {
    if SIZE.replace(size) != size {
        save(SIZE_PREFERENCE, size.key());
        crate::refresh_appearance();
    }
}
thread_local! { static SIZE:Cell<ExpandedSize>=const {Cell::new(ExpandedSize::Regular)}; static THEME:Cell<Theme>=const {Cell::new(Theme::Standard)}; }

unsafe fn string(value: &str) -> id {
    let text = NSString::alloc(nil).init_str(value);
    msg_send![text, autorelease]
}

pub fn current() -> Theme {
    THEME.get()
}
pub unsafe fn start() {
    let bundle: id = msg_send![class!(NSBundle), mainBundle];
    for font in FONT_RESOURCES {
        let url: id =
            msg_send![bundle,URLForResource:string(font) withExtension:string(FONT_EXTENSION)];
        if url != nil {
            CTFontManagerRegisterFontsForURL(url, PROCESS_SCOPE, ptr::null_mut());
        }
    }
    THEME.set(Theme::parse(&preference(PREFERENCE)));
    let size = preference(SIZE_PREFERENCE);
    SIZE.set(
        ExpandedSize::ALL
            .into_iter()
            .find(|s| s.key() == size)
            .unwrap_or(ExpandedSize::Regular),
    );
}
unsafe fn preference(key: &str) -> String {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let raw: id = msg_send![defaults,stringForKey:string(key)];
    if raw != nil {
        let bytes: *const std::ffi::c_char = msg_send![raw, UTF8String];
        if !bytes.is_null() {
            return CStr::from_ptr(bytes).to_string_lossy().into_owned();
        }
    }
    String::new()
}
unsafe fn save(key: &str, value: &str) {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let _: () = msg_send![defaults,setObject:string(value) forKey:string(key)];
}
pub unsafe fn select(theme: Theme) {
    if current() == theme {
        return;
    }
    save(PREFERENCE, theme.key());
    THEME.set(theme);
    if let Some(calendar) = crate::tabs::visible_calendar() {
        crate::calendar::refresh(calendar);
    }
    crate::refresh_appearance();
}

unsafe fn apply_font(control: id, base: id) {
    let size: f64 = msg_send![base, pointSize];
    let replacement: id = match current() {
        Theme::Pixel => msg_send![class!(NSFont),fontWithName:string(FAMILY_PIXEL) size:size*1.4],
        Theme::Beret => msg_send![class!(NSFont),fontWithName:string(FAMILY_BERET) size:size*1.12],
        Theme::VanGogh => {
            let descriptor: id = msg_send![base, fontDescriptor];
            let serif: id =
                msg_send![descriptor,fontDescriptorWithDesign:NSFontDescriptorSystemDesignSerif];
            if serif == nil {
                nil
            } else {
                msg_send![class!(NSFont),fontWithDescriptor:serif size:size]
            }
        }
        _ => base,
    };
    let _: () = msg_send![control,setFont:if replacement==nil{base}else{replacement}];
}
pub unsafe fn set_font(control: id, base: id) {
    if base != nil {
        objc_setAssociatedObject(
            control,
            ptr::addr_of!(ORIGINAL_FONT).cast(),
            base,
            RETAIN_NONATOMIC,
        );
        apply_font(control, base);
    }
}
pub unsafe fn update_fonts(view: id) {
    let base = objc_getAssociatedObject(view, ptr::addr_of!(ORIGINAL_FONT).cast());
    if base != nil {
        apply_font(view, base);
    }
    let children: id = msg_send![view, subviews];
    let count: usize = msg_send![children, count];
    for i in 0..count {
        update_fonts(msg_send![children,objectAtIndex:i]);
    }
}

#[test]
fn selectable_themes_match_swift_and_keep_legacy_vangogh() {
    for theme in Theme::SELECTABLE {
        assert_eq!(Theme::parse(theme.key()), theme);
    }
    assert!(!Theme::SELECTABLE.contains(&Theme::VanGogh));
    assert_eq!(Theme::parse("vangogh"), Theme::VanGogh);
    assert_eq!(Theme::parse("unknown"), Theme::Standard);
}
