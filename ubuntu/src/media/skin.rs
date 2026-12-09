use super::*;
use crate::shelf::state_file;
use std::{
    ffi::CString,
    fs,
    os::unix::{ffi::OsStrExt, fs::DirBuilderExt},
};
const PREF: &str = "notch/player-skin";
#[derive(Copy, Clone, Eq, PartialEq)]
pub(crate) enum Skin {
    Standard,
    Pixel,
    Cassette,
    VanGogh,
    Beret,
}
impl Skin {
    pub(crate) const ALL: [Self; 5] = [
        Self::Standard,
        Self::Pixel,
        Self::Cassette,
        Self::VanGogh,
        Self::Beret,
    ];
    fn id(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Pixel => "pixel",
            Self::Cassette => "cassette",
            Self::VanGogh => "vangogh",
            Self::Beret => "beret",
        }
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Pixel => "Pixel",
            Self::Cassette => "Cassette",
            Self::VanGogh => "Van Gogh",
            Self::Beret => "Béret",
        }
    }
}
pub(super) struct Selector {
    button: Obj,
    menu: Obj,
    items: [Obj; 5],
    pub selected: Cell<Skin>,
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_menu_button_new() -> Obj;
    fn gtk_menu_new() -> Obj;
    fn gtk_radio_menu_item_new_with_label_from_widget(group: Obj, title: Str) -> Obj;
    fn gtk_check_menu_item_set_active(item: Obj, on: Int);
    fn gtk_check_menu_item_get_active(item: Obj) -> Int;
    fn gtk_menu_shell_append(menu: Obj, item: Obj);
    fn gtk_menu_button_set_popup(button: Obj, menu: Obj);
    fn gtk_widget_get_visible(w: Obj) -> Int;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_file_set_contents(file: Str, data: Str, length: isize, error: *mut Obj) -> Int;
}
unsafe fn save(skin: Skin) -> bool {
    let Ok(path) = state_file(PREF) else {
        return false;
    };
    let Some(dir) = path.parent() else {
        return false;
    };
    if fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .is_err()
    {
        return false;
    }
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    g_file_set_contents(path.as_ptr(), cs(skin.id()).as_ptr(), -1, null_mut()) != FALSE
}

unsafe extern "C" fn select(w: Obj, _: Obj) {
    let Some(p) = player() else { return };
    let chooser = &p.skin;
    if gtk_check_menu_item_get_active(w) == FALSE {
        return;
    }
    let Some((_, skin)) = chooser
        .items
        .iter()
        .zip(Skin::ALL)
        .find(|(item, _)| **item == w)
    else {
        return;
    };
    if skin == chooser.selected.get() {
        return;
    }
    if save(skin) {
        chooser.selected.set(skin);
        if let Some(u) = crate::ui() {
            crate::set_open(u, u.expanded.get());
        }
        language::tooltip(chooser.button, "Style");
    } else {
        language::tooltip(chooser.button, "Could not save player style");
        if let Some((item, _)) = chooser
            .items
            .iter()
            .zip(Skin::ALL)
            .find(|(_, s)| *s == chooser.selected.get())
        {
            gtk_check_menu_item_set_active(*item, TRUE);
        }
        return;
    }
    chooser.display(p);
    p.pixel.update(p.state.borrow().as_ref(), p.open.get());
    p.cassette.update(p.state.borrow().as_ref(), p);
    update_position(p);
}
impl Selector {
    pub unsafe fn make(header: Obj) -> Self {
        let value = state_file(PREF)
            .ok()
            .and_then(|p| fs::read_to_string(p).ok())
            .unwrap_or_default();
        let selected = Skin::ALL
            .into_iter()
            .find(|s| s.id() == value.trim())
            .unwrap_or(Skin::Standard);
        let button = gtk_menu_button_new();
        language::tooltip(button, "Style");
        gtk_button_set_image(button, crate::icon("applications-graphics-symbolic", 16));
        let menu = gtk_menu_new();
        let mut group = null_mut();
        let items = Skin::ALL.map(|skin| {
            let item =
                gtk_radio_menu_item_new_with_label_from_widget(group, cs(skin.label()).as_ptr());
            language::menu(item, skin.label());
            group = item;
            gtk_menu_shell_append(menu, item);
            gtk_widget_show(item);
            if skin == selected {
                gtk_check_menu_item_set_active(item, TRUE)
            }
            signal!(item, "toggled", select);
            item
        });
        gtk_menu_button_set_popup(button, menu);
        pack(header, button, false);
        Self {
            button,
            menu,
            items,
            selected: Cell::new(selected),
        }
    }
    pub unsafe fn choosing(&self) -> bool {
        gtk_widget_get_visible(self.menu) != FALSE
    }
    pub unsafe fn display(&self, p: &Player) {
        let open = p.open.get();
        let current = self.selected.get();
        let themed_tab = crate::ui()
            .is_some_and(|u| matches!(u.tab.get(), crate::Tab::Files | crate::Tab::Mirror));
        gtk_widget_set_visible(self.button, (open || themed_tab) as Int);
        let open = open && !p.lyrics.showing();
        gtk_widget_set_visible(
            p.standard,
            (p.lyrics.reader.get().is_some() || (open && matches!(current, Skin::Standard | Skin::Beret))) as Int,
        );
        p.pixel.visible(open && current == Skin::Pixel);
        p.cassette.display(open && current == Skin::Cassette, p);
        p.vangogh.display(open && current == Skin::VanGogh, p);
    }
}

pub(crate) unsafe fn choose(index: usize) {
    if let Some(item) = player().and_then(|p| p.skin.items.get(index)) {
        gtk_check_menu_item_set_active(*item, TRUE);
    }
}
