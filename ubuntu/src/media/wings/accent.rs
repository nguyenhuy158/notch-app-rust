use super::*;
use std::fs;

const FILE: &str = "notch/music-accent";
const ARTWORK: &str = "artwork";
const FIXED: &str = "fixed";
const DEFAULT_FIXED: u32 = 0xff8a3d;
const CHANNEL: u32 = 0xff;
const RED_SHIFT: u32 = 16;
const GREEN_SHIFT: u32 = 8;
const HEX_LEN: usize = 6;
const CENTER_SCREEN: Int = 3;
const OK: Int = -5;
pub(crate) const MENU: &str = "Music color";
pub(crate) const USE_ART: &str = "Use album artwork";
pub(crate) const PICK: &str = "Choose fixed color…";
type Color = (f64, f64, f64);
thread_local! {
    static COLOR: Cell<Option<u32>> = const { Cell::new(None) };
    static LAST_FIXED: Cell<u32> = const { Cell::new(DEFAULT_FIXED) };
    static CSS: Cell<Obj> = const { Cell::new(null_mut()) };
}

#[repr(C)]
struct Rgba {
    red: f64,
    green: f64,
    blue: f64,
    alpha: f64,
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_window_set_position(window: Obj, position: Int);
    fn gtk_color_chooser_dialog_new(title: Str, parent: Obj) -> Obj;
    fn gtk_color_chooser_set_rgba(chooser: Obj, color: *const Rgba);
    fn gtk_color_chooser_get_rgba(chooser: Obj, color: *mut Rgba);
    fn gtk_color_chooser_set_use_alpha(chooser: Obj, on: Int);
}

fn unpack(rgb: u32) -> Color {
    let component = |shift| f64::from((rgb >> shift) & CHANNEL) / f64::from(CHANNEL);
    (
        component(RED_SHIFT),
        component(GREEN_SHIFT),
        component(0u32),
    )
}
fn pack_rgb((r, g, b): Color) -> u32 {
    let component = |v: f64| (v.clamp(0., 1.) * f64::from(CHANNEL)).round() as u32;
    (component(r) << RED_SHIFT) | (component(g) << GREEN_SHIFT) | component(b)
}
fn decode(s: &str) -> Option<(bool, u32)> {
    let (mode, hex) = s.trim().split_once(' ')?;
    if !matches!(mode, ARTWORK | FIXED)
        || hex.len() != HEX_LEN
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some((mode == FIXED, u32::from_str_radix(hex, 16).ok()?))
}
pub(super) fn effective(art: Color) -> Color {
    COLOR.get().map(unpack).unwrap_or(art)
}
unsafe fn save(fixed: bool, rgb: u32) {
    let mode = if fixed { FIXED } else { ARTWORK };
    if crate::opening::save_choice(FILE, &format!("{mode} {rgb:06x}")) {
        COLOR.set(fixed.then_some(rgb));
        LAST_FIXED.set(rgb);
        refresh();
    }
}
pub(crate) unsafe extern "C" fn artwork(_: Obj, _: Obj) {
    save(false, LAST_FIXED.get());
}
pub(crate) unsafe extern "C" fn choose(_: Obj, _: Obj) {
    let Some(u) = crate::ui() else { return };
    let dialog = gtk_color_chooser_dialog_new(cs(crate::language::text(PICK)).as_ptr(), u.window);
    gtk_window_set_position(dialog, CENTER_SCREEN);
    gtk_window_set_keep_above(dialog, TRUE);
    let (red, green, blue) = unpack(LAST_FIXED.get());
    let mut color = Rgba {
        red,
        green,
        blue,
        alpha: 1.,
    };
    gtk_color_chooser_set_use_alpha(dialog, FALSE);
    gtk_color_chooser_set_rgba(dialog, &color);
    if gtk_dialog_run(dialog) == OK {
        gtk_color_chooser_get_rgba(dialog, &mut color);
        save(true, pack_rgb((color.red, color.green, color.blue)));
    }
    gtk_widget_destroy(dialog);
}
pub(super) unsafe fn start(widget: Obj) {
    if let Some((fixed, rgb)) = crate::shelf::state_file(FILE)
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| decode(&s))
    {
        LAST_FIXED.set(rgb);
        COLOR.set(fixed.then_some(rgb));
    }
    let css = gtk_css_provider_new();
    gtk_style_context_add_provider_for_screen(gtk_widget_get_screen(widget), css, CSS_PRIORITY + 1);
    CSS.set(css);
    g_object_unref(css);
    refresh();
}
pub(super) unsafe fn refresh() {
    let Some(w) = wings() else { return };
    let rgb = pack_rgb(effective(w.accent.get()));
    if !CSS.get().is_null() {
        let style = format!("#music scale highlight {{ background: #{rgb:06x}; }}");
        gtk_css_provider_load_from_data(CSS.get(), cs(&style).as_ptr(), -1, null_mut());
    }
    for side in &w.sides {
        gtk_widget_queue_draw(side.bars);
    }
    glow::refresh();
}

#[test]
fn persisted_color_round_trips_and_rejects_invalid_modes() {
    assert_eq!(decode("fixed 1fc0ef"), Some((true, 0x1fc0ef)));
    assert_eq!(pack_rgb(unpack(0x1fc0ef)), 0x1fc0ef);
    assert_eq!(decode("artwork ff8a3d"), Some((false, DEFAULT_FIXED)));
    assert!(decode("fixed bad").is_none());
    assert!(decode("other 0aa0ff").is_none());
}
