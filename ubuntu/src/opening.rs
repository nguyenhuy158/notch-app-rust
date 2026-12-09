mod order;
mod layout;
use crate::media::wings;
use crate::{cancel, cs, gtk::*, icon, language, pack, set_open, shelf::state_file, ui, Tab};
use std::cell::Cell;
use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

const WING_SETTINGS: [(&str, &str); 2] = [
    ("notch/wing-left", "Left wing"),
    ("notch/wing-right", "Right wing"),
];
const FILE: &str = "notch/open-mode";
const TICK_MS: u32 = 32;
const DWELL: Duration = Duration::from_millis(120);
const MAX_DWELL: Duration = Duration::from_millis(450);
const SLOW: f64 = 320.;
const MEDIUM: f64 = 900.;
const CHOICES: [(&str, &str, Option<u32>); 6] = [
    ("smart", "Smart hover", None),
    ("instant", "Open immediately", Some(0)),
    ("150ms", "Hover for 0.15 seconds", Some(150)),
    ("300ms", "Hover for 0.3 seconds", Some(300)),
    ("500ms", "Hover for 0.5 seconds", Some(500)),
    ("click", "Click only", None),
];
const SIZE_FILE: &str = "notch/expanded-size";
const SIZES: [(&str, &str, f64); 3] = [
    ("regular", "Regular", 1.0),
    ("compact", "Compact", 0.88),
    ("large", "Large", 1.15),
];
const SIZE_MENU: &str = "Expanded size";
const DISPLAY_FILE: &str = "notch/display";
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Display { Primary, Pointer, All }
const DISPLAYS: [(&str, &str, Display); 3] = [
    ("main", "Primary display", Display::Primary),
    ("mouse", "Display under pointer", Display::Pointer),
    ("all", "All screens (synced)", Display::All),
];
const TAB_FILE: &str = "notch/open-tab";
const TAB_MENU: &str = "Open to";
const TABS: [(&str, &str, Option<Tab>); 9] = [
    ("last", "Last used tab", None),
    ("ai",crate::usage::tab::TITLE,Some(Tab::Ai)),
    ("projects",crate::projects::TITLE,Some(Tab::Projects)),
    ("media", "Music and calendar", Some(Tab::Media)),
    ("files", "File shelf", Some(Tab::Files)),
    ("calendar", "Calendar", Some(Tab::Calendar)),
    ("sound", "Sound", Some(Tab::Sound)),
    ("mirror", "Camera mirror", Some(Tab::Mirror)),
    ("system", "System", Some(Tab::System)),
];
const SMART: usize = 0;

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_check_menu_item_new_with_label(label: Str) -> Obj;
    fn gtk_menu_button_new() -> Obj;
    fn gtk_menu_button_set_popup(button: Obj, menu: Obj);
    fn gtk_menu_item_new_with_label(label: Str) -> Obj;
    fn gtk_menu_item_set_submenu(item: Obj, menu: Obj);
    fn gtk_menu_new() -> Obj;
    fn gtk_menu_shell_append(menu: Obj, item: Obj);
    fn gtk_radio_menu_item_new_with_label_from_widget(group: Obj, label: Str) -> Obj;
    fn gtk_check_menu_item_set_active(item: Obj, active: Int);
    fn gtk_check_menu_item_get_active(item: Obj) -> Int;
    fn gtk_widget_get_visible(w: Obj) -> Int;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_file_set_contents(path: Str, data: Str, len: isize, error: *mut Obj) -> Int;
}
pub(super) struct Opening {
    size_rows: [Obj; SIZES.len()],
    size_index: Cell<usize>,
    display_rows: [Obj; DISPLAYS.len()],
    pub(super) display: Cell<Display>,
    language_rows: [Obj; language::OPTIONS.len()],
    language_index: Cell<usize>,
    order: order::Order,
    pub(super) layout: layout::Layout,
    wing_rows: [[Obj; wings::CHOICES.len()]; 2],
    wing_choices: Cell<[wings::Choice; 2]>,
    menu: Obj,
    rows: [Obj; CHOICES.len()],
    tab_rows: [Obj; TABS.len()],
    tab_index: Cell<usize>,
    mode: Cell<usize>,
    timer: Cell<UInt>,
    entered: Cell<Instant>,
    position: Cell<(f64, f64)>,
    sample: Cell<(Instant, f64, f64)>,
}
impl Opening {
    pub unsafe fn new(
        header: Obj, navigation: Obj, actions: [Obj; 2], buttons: [Obj; order::COUNT],
    ) -> Self {
        let mode = saved_choice(FILE, &CHOICES);
        let tab = saved_choice(TAB_FILE, &TABS);
        let button = gtk_menu_button_new();
        gtk_button_set_image(button, icon("preferences-system-symbolic", 16));
        language::tooltip(button, "Settings");
        pack(header, button, false);
        let menu = gtk_menu_new();
        let language_index = saved_choice(language::FILE, &language::OPTIONS);
        language::select(language_index);
        let submenu = gtk_menu_new();
        let entry = menu_item("Language");
        gtk_menu_item_set_submenu(entry, submenu);
        gtk_menu_shell_append(menu, entry);
        gtk_widget_show(entry);
        let language_rows = choices(submenu, &language::OPTIONS, language_index);
        let display_index = saved_choice(DISPLAY_FILE, &DISPLAYS);
        let size_index = saved_choice(SIZE_FILE, &SIZES);
        let submenu = gtk_menu_new();
        let entry = menu_item(SIZE_MENU);
        gtk_menu_item_set_submenu(entry, submenu);
        gtk_menu_shell_append(menu, entry);
        gtk_widget_show(entry);
        let size_rows = choices(submenu, &SIZES, size_index);
        let display_rows = {
            let submenu = gtk_menu_new();
            let entry = menu_item("Display");
            gtk_menu_item_set_submenu(entry, submenu);
            gtk_menu_shell_append(menu, entry);
            gtk_widget_show(entry);
            choices(submenu, &DISPLAYS, display_index)
        };
        let colors = gtk_menu_new();
        let toggle=gtk_check_menu_item_new_with_label(cs(crate::usage::tab::SETTING_TITLE).as_ptr());
        language::menu(toggle,crate::usage::tab::SETTING_TITLE);
        gtk_check_menu_item_set_active(toggle,crate::usage::tab::enabled() as Int);
        gtk_menu_shell_append(menu,toggle);gtk_widget_show(toggle);
        signal!(toggle,"toggled",ai_visible);
        let usage = menu_item(crate::usage::TITLE);
        gtk_menu_shell_append(menu, usage);
        gtk_widget_show(usage);
        signal!(usage,"activate",crate::usage::show);
        let chirp=menu_item("Chirp");
        gtk_menu_shell_append(menu,chirp);gtk_widget_show(chirp);signal!(chirp,"activate",crate::chirp::settings);
        let color = menu_item(wings::accent::MENU);
        gtk_menu_item_set_submenu(color, colors);
        gtk_menu_shell_append(menu, color);
        gtk_widget_show(color);
        let art = menu_item(wings::accent::USE_ART);
        let fixed = menu_item(wings::accent::PICK);
        for item in [art, fixed] {
            gtk_menu_shell_append(colors, item);
            gtk_widget_show(item);
        }
        signal!(art, "activate", wings::accent::artwork);
        signal!(fixed, "activate", wings::accent::choose);
        let biometric = menu_item(crate::biometrics::TITLE);
        gtk_menu_shell_append(menu, biometric);
        gtk_widget_show(biometric);
        signal!(biometric,"activate",crate::biometrics::show);
        let rows = choices(menu, &CHOICES, mode);
        let caps = gtk_check_menu_item_new_with_label(cs(crate::media::wings::caps::SETTING).as_ptr());
        language::menu(caps, crate::media::wings::caps::SETTING);
        gtk_check_menu_item_set_active(caps, crate::media::wings::caps::enabled() as Int);
        gtk_menu_shell_append(menu, caps);
        gtk_widget_show(caps);
        signal!(caps, "toggled", change_caps);
        use crate::media::wings::input;
        let input_setting=gtk_check_menu_item_new_with_label(cs(input::SETTING).as_ptr());
        language::menu(input_setting,input::SETTING);
        gtk_check_menu_item_set_active(input_setting,input::enabled() as Int);
        gtk_menu_shell_append(menu,input_setting);
        gtk_widget_show(input_setting);
        signal!(input_setting,"toggled",change_input);
        let hud = gtk_check_menu_item_new_with_label(cs(crate::media::wings::hud::SETTING).as_ptr());
        language::menu(hud, crate::media::wings::hud::SETTING);
        gtk_check_menu_item_set_active(hud, crate::media::wings::hud::enabled() as Int);
        gtk_menu_shell_append(menu, hud);
        gtk_widget_show(hud);
        signal!(hud, "toggled", change_hud);
        let push = gtk_check_menu_item_new_with_label(cs(crate::push::SETTING_LABEL).as_ptr());
        language::menu(push,crate::push::SETTING_LABEL);
        gtk_check_menu_item_set_active(push,crate::push::enabled() as Int);
        gtk_menu_shell_append(menu,push);
        gtk_widget_show(push);
        signal!(push,"toggled",change_push);
        let network = gtk_check_menu_item_new_with_label(cs(crate::network::LABEL).as_ptr());
        language::menu(network, crate::network::LABEL);
        gtk_check_menu_item_set_active(network,crate::network::enabled() as Int);
        gtk_menu_shell_append(menu,network);
        gtk_widget_show(network);
        signal!(network,"toggled",change_network);
        let live = gtk_check_menu_item_new_with_label(cs(crate::live::SETTING).as_ptr());
        language::menu(live, crate::live::SETTING);
        gtk_check_menu_item_set_active(live, crate::live::enabled() as Int);
        gtk_menu_shell_append(menu, live);
        gtk_widget_show(live);
        signal!(live, "toggled", change_live);
        let lyrics = gtk_check_menu_item_new_with_label(cs("Look up lyrics on LRCLIB").as_ptr());
        language::menu(lyrics, "Look up lyrics on LRCLIB");
        gtk_check_menu_item_set_active(lyrics, crate::media::lyrics::online() as Int);
        gtk_menu_shell_append(menu, lyrics);
        gtk_widget_show(lyrics);
        signal!(lyrics, "toggled", change_lyrics);
        let mascot = gtk_check_menu_item_new_with_label(cs("Show notch pet").as_ptr());
        language::menu(mascot, "Show notch pet");
        gtk_check_menu_item_set_active(mascot, crate::mascot::enabled() as Int);
        gtk_menu_shell_append(menu, mascot);
        gtk_widget_show(mascot);
        signal!(mascot, "toggled", change_mascot);
        let glow = gtk_check_menu_item_new_with_label(cs("Album artwork glow").as_ptr());
        language::menu(glow, "Album artwork glow");
        gtk_check_menu_item_set_active(glow, crate::media::wings::glow::enabled() as Int);
        gtk_menu_shell_append(menu, glow);
        gtk_widget_show(glow);
        signal!(glow, "toggled", change_glow);
        let indices = WING_SETTINGS.map(|(file, _)| saved_choice(file, &wings::CHOICES));
        let initial = indices.map(|i| wings::CHOICES[i].2);
        wings::configure(initial);
        let wing_rows = std::array::from_fn(|i| {
            let submenu = gtk_menu_new();
            let entry = menu_item(WING_SETTINGS[i].1);
            gtk_menu_item_set_submenu(entry, submenu);
            gtk_menu_shell_append(menu, entry);
            gtk_widget_show(entry);
            choices(submenu, &wings::CHOICES, indices[i])
        });
        let submenu = gtk_menu_new();
        let item = menu_item(TAB_MENU);
        gtk_menu_item_set_submenu(item, submenu);
        gtk_menu_shell_append(menu, item);
        gtk_widget_show(item);
        let tab_rows = choices(submenu, &TABS, tab);
        let order = order::Order::new(navigation, buttons);
        let reorder = menu_item("Tab order…");
        signal!(reorder, "activate", order::edit);
        let pet = crate::pet::settings();
        let qr = menu_item(crate::vietqr::TITLE);
        signal!(qr, "activate", crate::vietqr::show);
        let premium = menu_item("Roost Premium…");
        signal!(premium, "activate", crate::premium::choose);
        let clean = menu_item("Clean keyboard");
        signal!(clean, "activate", crate::cleaner::choose);
        let collapse = menu_item("Collapse Notch");
        let quit = menu_item("Quit Notch");
        signal!(collapse, "activate", crate::close_button);
        signal!(quit, "activate", crate::quit);
        for action in [reorder, pet, qr, premium, clean, collapse, quit] {
            gtk_menu_shell_append(menu, action);
            gtk_widget_show(action);
        }
        crate::welcome::settings(menu);
        let layout = layout::Layout::new(header, menu, actions);
        gtk_menu_button_set_popup(button, menu);
        let now = Instant::now();
        Self {
            size_rows,
            size_index: Cell::new(size_index),
            display_rows,
            display: Cell::new(DISPLAYS[display_index].2),
            language_rows,
            language_index: Cell::new(language_index),
            layout,
            wing_rows,
            wing_choices: Cell::new(initial),
            order,
            menu,
            rows,
            tab_rows,
            tab_index: Cell::new(tab),
            mode: Cell::new(mode),
            timer: Cell::new(0),
            entered: Cell::new(now),
            position: Cell::new((0., 0.)),
            sample: Cell::new((now, 0., 0.)),
        }
    }
    pub fn expanded_scale(&self) -> f64 { SIZES[self.size_index.get()].2 }
    pub fn preferred_tab(&self) -> Option<Tab> {
        TABS[self.tab_index.get()].2.filter(|tab|*tab!=Tab::Ai || ui().is_some_and(|u|u.ai.enabled.get()))
    }
    pub unsafe fn menu_open(&self) -> bool {
        self.layout.editing.get() || gtk_widget_get_visible(self.menu) != FALSE
    }
    pub unsafe fn stop(&self) {
        cancel(&self.timer)
    }
}
fn saved_choice<T>(file: &str, choices: &[(&str, &str, T)]) -> usize {
    state_file(file)
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|saved| choices.iter().position(|(key, _, _)| *key == saved.trim()))
        .unwrap_or_default()
}
unsafe fn menu_item(key: &'static str) -> Obj {
    let item = gtk_menu_item_new_with_label(cs(key).as_ptr());
    language::menu(item, key);
    item
}
unsafe fn choices<T, const N: usize>(
    menu: Obj,
    options: &[(&'static str, &'static str, T); N],
    active: usize,
) -> [Obj; N] {
    let mut group = null_mut();
    let rows = std::array::from_fn(|i| {
        let title = options[i].1;
        let item = gtk_radio_menu_item_new_with_label_from_widget(group, cs(title).as_ptr());
        language::menu(item, title);
        group = item;
        gtk_menu_shell_append(menu, item);
        gtk_widget_show(item);
        signal!(item, "toggled", selected);
        item
    });
    gtk_check_menu_item_set_active(rows[active], TRUE);
    rows
}
unsafe extern "C" fn selected(item: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    if gtk_check_menu_item_get_active(item) == FALSE {
        return;
    }
    if let Some(index) = u.opening.language_rows.iter().position(|&row| row == item) {
        let old = u.opening.language_index.get();
        if index != old {
            if save_choice(language::FILE, language::OPTIONS[index].0) {
                u.opening.language_index.set(index);
                language::select(index);
                crate::usage::tab::redraw();
                u.calendar.language_changed();
                u.system.language_changed();
                u.files.language_changed();
                u.opening.layout.refresh_labels();
            } else {
                gtk_check_menu_item_set_active(u.opening.language_rows[old], TRUE);
            }
        }
        return;
    }
    if let Some(index) = u.opening.size_rows.iter().position(|&row| row == item) {
        let previous = u.opening.size_index.get();
        if index != previous {
            if save_choice(SIZE_FILE, SIZES[index].0) {
                u.opening.size_index.set(index);
                if u.expanded.get() { crate::render_open(u, true); }
            } else {
                gtk_check_menu_item_set_active(u.opening.size_rows[previous], TRUE);
            }
        }
        return;
    }
    let rows = u.opening.display_rows;
    if let Some(index) = rows.iter().position(|&row| row == item) {
        let (key, _, mode) = DISPLAYS[index];
        if mode != u.opening.display.get() {
            if save_choice(DISPLAY_FILE, key) {
                u.opening.display.set(mode);
                crate::apply_display_mode(u);
            } else {
                if let Some(previous) = DISPLAYS.iter().position(|choice| choice.2 == u.opening.display.get()) { gtk_check_menu_item_set_active(rows[previous], TRUE); }
            }
        }
        return;
    }
    for (side, rows) in u.opening.wing_rows.iter().enumerate() {
        if let Some(index) = rows.iter().position(|&row| row == item) {
            let (key, _, choice) = wings::CHOICES[index];
            let mut previous = u.opening.wing_choices.get();
            if previous[side] == choice {
                return;
            }
            if save_choice(WING_SETTINGS[side].0, key) {
                previous[side] = choice;
                u.opening.wing_choices.set(previous);
                wings::configure(previous);
            } else if let Some(i) = wings::CHOICES
                .iter()
                .position(|item| item.2 == previous[side])
            {
                gtk_check_menu_item_set_active(rows[i], TRUE);
            }
            return;
        }
    }
    let (file, key) = if let Some(mode) = u.opening.rows.iter().position(|&row| row == item) {
        u.opening.mode.set(mode);
        (FILE, CHOICES[mode].0)
    } else if let Some(tab) = u.opening.tab_rows.iter().position(|&row| row == item) {
        u.opening.tab_index.set(tab);
        (TAB_FILE, TABS[tab].0)
    } else {
        return;
    };
    save_choice(file, key);
}
pub(crate) fn save_choice(file: &str, value: &str) -> bool {
    let Ok(path) = state_file(file) else {
        return false;
    };
    if !path
        .parent()
        .is_some_and(|dir| fs::create_dir_all(dir).is_ok())
    {
        return false;
    }
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    unsafe { g_file_set_contents(path.as_ptr(), cs(value).as_ptr(), -1, null_mut()) != FALSE }
}
pub unsafe extern "C" fn enter(_: Obj, x: f64, y: f64, _: Obj) {
    if crate::usage::popover::is_open() || ui().is_some_and(|u|u.welcome.showing()){return;}
    let Some(u) = ui() else { return };
    cancel(&u.leave);
    let o = &u.opening;
    o.stop();
    if u.expanded.get() || u.push.size().is_some() {
        return;
    }
    let mode = o.mode.get();
    let now = Instant::now();
    o.entered.set(now);
    o.sample.set((now, x, y));
    o.position.set((x, y));
    match CHOICES[mode].2 {
        Some(0) => set_open(u, true),
        Some(delay) => o.timer.set(g_timeout_add(delay, check, null_mut())),
        None if mode == SMART => o.timer.set(g_timeout_add(TICK_MS, check, null_mut())),
        _ => {}
    }
}
pub unsafe extern "C" fn motion(_: Obj, x: f64, y: f64, _: Obj) {
    if let Some(u) = ui() {
        u.opening.position.set((x, y))
    }
}
fn intent(dwell: Duration, speed: f64) -> bool {
    speed < SLOW || (dwell >= DWELL && speed < MEDIUM) || dwell >= MAX_DWELL
}
unsafe extern "C" fn check(_: Obj) -> Int {
    let Some(u) = ui() else { return FALSE };
    let o = &u.opening;
    let now = Instant::now();
    let (x, y) = o.position.get();
    let (at, px, py) = o.sample.replace((now, x, y));
    let speed = (x - px).hypot(y - py) / (now - at).as_secs_f64();
    if o.mode.get() == SMART && !intent(now - o.entered.get(), speed) {
        return TRUE;
    }
    o.timer.set(0);
    set_open(u, true);
    FALSE
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smart_hover_waits_for_a_fast_pass_and_opens_on_dwell() {
        assert!(!intent(Duration::from_millis(32), 1200.));
        assert!(intent(Duration::from_millis(32), 200.));
        assert!(intent(DWELL, 600.));
        assert!(intent(MAX_DWELL, 1200.));
    }
}

unsafe extern "C" fn change_glow(item: Obj, _: Obj) {
    let on = gtk_check_menu_item_get_active(item) != FALSE;
    use crate::media::wings::glow;
    if on == glow::enabled() {
        return;
    }
    if save_choice(glow::SETTING, if on { glow::ON } else { glow::OFF }) {
        glow::set_enabled(on);
    } else {
        gtk_check_menu_item_set_active(item, glow::enabled() as Int);
    }
}

unsafe extern "C" fn change_lyrics(item: Obj, _: Obj) {
    let on = gtk_check_menu_item_get_active(item) != FALSE;
    if on != crate::media::lyrics::online() && !crate::media::lyrics::set_online(on) {
        gtk_check_menu_item_set_active(item, (!on) as Int);
    }
}

unsafe extern "C" fn change_caps(item: Obj, _: Obj) {
    let on = gtk_check_menu_item_get_active(item) != FALSE;
    if !crate::media::wings::caps::set_enabled(on) {
        gtk_check_menu_item_set_active(item, (!on) as Int);
    }
}
unsafe extern "C" fn change_hud(item: Obj, _: Obj) {
    let on = gtk_check_menu_item_get_active(item) != FALSE;
    if !crate::media::wings::hud::set_enabled(on) {
        gtk_check_menu_item_set_active(item, (!on) as Int);
    }
}

unsafe extern "C" fn change_push(item:Obj,_:Obj){
    let on=gtk_check_menu_item_get_active(item)!=FALSE;
    if on!=crate::push::enabled() && !crate::push::set_enabled(on) {
        gtk_check_menu_item_set_active(item,(!on) as Int);
    }
}

unsafe extern "C" fn change_mascot(row: Obj, _: Obj) {
    crate::mascot::set_enabled(gtk_check_menu_item_get_active(row) != FALSE);
}


unsafe extern "C" fn change_live(item: Obj, _: Obj) {
    let on = gtk_check_menu_item_get_active(item) != FALSE;
    if on != crate::live::enabled() && !crate::live::set_enabled(on) {
        gtk_check_menu_item_set_active(item, (!on) as Int);
    }
}

unsafe extern "C" fn change_network(row: Obj, _: Obj) {
    let on = gtk_check_menu_item_get_active(row) != FALSE;
    if on != crate::network::enabled() && !crate::network::set_enabled(on) {
        gtk_check_menu_item_set_active(row, (!on) as Int);
    }
}

pub(super) fn has_chirp_wing()->bool{ui().is_some_and(|u|u.opening.wing_choices.get().contains(&wings::Choice::Chirp))}
pub(super) unsafe fn set_chirp_wing(on:bool){
 let Some(u)=ui() else{return};let current=u.opening.wing_choices.get();
 let selected=if on{wings::Choice::Chirp}else{wings::Choice::Auto};
 let Some(index)=wings::CHOICES.iter().position(|x|x.2==selected)else{return};
 for (side,choice) in current.iter().enumerate(){if (on && side==1)||(!on && *choice==wings::Choice::Chirp){gtk_check_menu_item_set_active(u.opening.wing_rows[side][index],TRUE);}}
}

unsafe extern "C" fn ai_visible(toggle:Obj,_:Obj){
    let shown=gtk_check_menu_item_get_active(toggle)!=FALSE;
    if save_choice(crate::usage::tab::SETTING,if shown{"on"}else{"off"}){
        if let Some(u)=ui(){u.ai.enabled.set(shown);u.ai.display(u.expanded.get() && u.tab.get()==Tab::Ai);if !shown && u.tab.get()==Tab::Ai{crate::select_tab(u,Tab::Media);}}
    }else{gtk_check_menu_item_set_active(toggle,crate::usage::tab::enabled() as Int);}
}

unsafe extern "C" fn change_input(item:Obj,_:Obj){
 use crate::media::wings::input;
 let on=gtk_check_menu_item_get_active(item)!=FALSE;
 if !input::set_enabled(on){gtk_check_menu_item_set_active(item,input::enabled() as Int);}
}
