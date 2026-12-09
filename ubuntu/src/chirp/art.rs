use crate::{gtk::*, media::artwork};
use std::{cell::Cell, ptr::null_mut};
#[derive(Clone, Copy)]
pub(super) enum Art {
    Due,
    Empty,
    Think,
    Card,
    Yay,
    Oops,
    Sleep,
}
const ICON: Int = 15;
const MASCOT: Int = 46;
const IMAGES: [&[u8]; 7] = [
    include_bytes!("../../../Resources/Chirp/due.png"),
    include_bytes!("../../../Resources/Chirp/empty.png"),
    include_bytes!("../../../Resources/Chirp/think.png"),
    include_bytes!("../../../Resources/Chirp/card.png"),
    include_bytes!("../../../Resources/Chirp/yay.png"),
    include_bytes!("../../../Resources/Chirp/oops.png"),
    include_bytes!("../../../Resources/Chirp/sleep.png"),
];
thread_local! {static CACHE:Cell<[Obj;IMAGES.len()]>=const{Cell::new([null_mut();IMAGES.len()])};}
extern "C" {
    fn gtk_image_new() -> Obj;
    fn gtk_image_set_from_pixbuf(widget: Obj, pix: Obj);
}
pub(super) unsafe fn set(widget: Obj, art: Art) {
    let i = art as usize;
    let mut items = CACHE.get();
    if items[i].is_null() {
        let size = match art {
            Art::Due | Art::Empty => ICON,
            _ => MASCOT,
        };
        items[i] = artwork(IMAGES[i], size, size);
        CACHE.set(items);
    }
    gtk_image_set_from_pixbuf(widget, items[i]);
}
pub(super) unsafe fn image(art: Art) -> Obj {
    let w = gtk_image_new();
    set(w, art);
    w
}
