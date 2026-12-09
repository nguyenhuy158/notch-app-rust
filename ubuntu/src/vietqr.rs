#[path = "../../shared/vietqr.rs"]
mod transfer;
use crate::{gtk::*, language, pack, ui};
use qrcode::{render::svg, EcLevel, QrCode};
use std::ffi::CStr;

pub const TITLE: &str = "VietQR";
const GTK_WIN_POS_CENTER_ALWAYS: Int = 3;
const BORDER: UInt = 16;
const SPACING: Int = 6;
const QR_PIXELS: u32 = 240;
const NATURAL_SIZE: Int = -1;
const FORM_ERROR: &str =
    "Enter a valid account number and a positive whole VND amount, or leave the amount blank.";

extern "C" {
    fn gtk_dialog_new() -> Obj;
    fn gtk_dialog_get_content_area(d: Obj) -> Obj;
    fn gtk_dialog_add_button(d: Obj, label: Str, response: Int) -> Obj;
    fn gtk_window_set_position(d: Obj, position: Int);
    fn gtk_window_set_transient_for(d: Obj, owner: Obj);
    fn gtk_container_set_border_width(widget: Obj, width: UInt);
    fn gtk_box_set_spacing(widget: Obj, spacing: Int);
    fn gtk_button_new_with_label(text: Str) -> Obj;
    fn gtk_button_get_label(button: Obj) -> Str;
    fn gtk_entry_set_text(entry: Obj, text: Str);
    fn gtk_entry_new() -> Obj;
    fn gtk_entry_get_text(field: Obj) -> Str;
    fn gtk_combo_box_text_new() -> Obj;
    fn gtk_combo_box_text_append_text(combo: Obj, text: Str);
    fn gtk_combo_box_set_active(combo: Obj, index: Int);
    fn gtk_combo_box_get_active(combo: Obj) -> Int;
    fn gtk_image_new_from_pixbuf(pixbuf: Obj) -> Obj;
    fn gtk_label_set_mnemonic_widget(label: Obj, widget: Obj);
    fn gtk_label_set_line_wrap(label: Obj, wrap: Int);
}
unsafe fn dialog(parent: Obj) -> (Obj, Obj) {
    let d = gtk_dialog_new();
    gtk_window_set_title(d, cs(TITLE).as_ptr());
    gtk_window_set_transient_for(d, parent);
    gtk_window_set_position(d, GTK_WIN_POS_CENTER_ALWAYS);
    let area = gtk_dialog_get_content_area(d);
    gtk_container_set_border_width(area, BORDER);
    gtk_box_set_spacing(area, SPACING);
    (d, area)
}
unsafe fn field(area: Obj, title: &str, widget: Obj) {
    let label = gtk_label_new(cs(language::text(title)).as_ptr());
    gtk_label_set_xalign(label, 0.);
    gtk_label_set_mnemonic_widget(label, widget);
    pack(area, label, false);
    pack(area, widget, false);
}
unsafe fn entry_value(entry: Obj) -> String {
    CStr::from_ptr(gtk_entry_get_text(entry))
        .to_string_lossy()
        .trim()
        .to_owned()
}
unsafe extern "C" fn pick_amount(button: Obj, entry: Obj) {
    let label = CStr::from_ptr(gtk_button_get_label(button)).to_bytes();
    if let Some((_, amount)) = transfer::QUICK
        .iter()
        .find(|(title, _)| title.as_bytes() == label)
    {
        let value = amount.to_string();
        let next = if entry_value(entry) == value {
            ""
        } else {
            &value
        };
        gtk_entry_set_text(entry, cs(next).as_ptr());
    }
}

unsafe fn quick_amounts(area: Obj, entry: Obj) {
    let row = gtk_box_new(HORIZONTAL, SPACING);
    for (title, _) in transfer::QUICK {
        let button = gtk_button_new_with_label(cs(title).as_ptr());
        g_signal_connect_data(
            button,
            cs("clicked").as_ptr(),
            Some(std::mem::transmute::<*const (), Callback>(
                pick_amount as *const (),
            )),
            entry,
            None,
            0,
        );
        pack(row, button, true);
    }
    pack(area, row, false);
}

unsafe fn preview(parent: Obj, text: &str, summary: &str) -> bool {
    let Ok(code) = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M) else {
        return false;
    };
    let svg = code
        .render::<svg::Color>()
        .min_dimensions(QR_PIXELS, QR_PIXELS)
        .build();
    let pix = crate::media::artwork(svg.as_bytes(), NATURAL_SIZE, NATURAL_SIZE);
    if pix.is_null() {
        return false;
    }
    let (d, area) = dialog(parent);
    let image = gtk_image_new_from_pixbuf(pix);
    g_object_unref(pix);
    pack(area, image, false);
    pack(area, gtk_label_new(cs(summary).as_ptr()), false);
    gtk_dialog_add_button(d, cs(language::text("Close")).as_ptr(), CANCEL);
    gtk_widget_show_all(d);
    gtk_dialog_run(d);
    gtk_widget_destroy(d);
    true
}
pub unsafe extern "C" fn show(_: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    let (d, area) = dialog(u.window);
    let bank = gtk_combo_box_text_new();
    for (name, _) in transfer::BANKS {
        gtk_combo_box_text_append_text(bank, cs(name).as_ptr())
    }
    gtk_combo_box_set_active(bank, 0);
    let account = gtk_entry_new();
    let amount = gtk_entry_new();
    field(area, "Receiving bank", bank);
    field(area, "Bank account", account);
    field(area, "Amount in VND (optional)", amount);
    quick_amounts(area, amount);
    let hint = gtk_label_new(cs("").as_ptr());
    gtk_label_set_line_wrap(hint, TRUE);
    pack(area, hint, false);
    gtk_dialog_add_button(d, cs(language::text("Close")).as_ptr(), CANCEL);
    gtk_dialog_add_button(d, cs(language::text("Generate QR")).as_ptr(), ACCEPT);
    gtk_widget_show_all(d);
    while gtk_dialog_run(d) == ACCEPT {
        let Some(&(name, bin)) = transfer::BANKS.get(gtk_combo_box_get_active(bank) as usize)
        else {
            continue;
        };
        let account = entry_value(account);
        let amount = entry_value(amount);
        if let Some(text) = transfer::payload(bin, &account, &amount) {
            let display = if amount.is_empty() {
                language::text("Amount chosen by sender").to_owned()
            } else {
                format!("{} VND", amount.trim_start_matches('0'))
            };
            if preview(d, &text, &format!("{name} · {account}\n{display}")) {
                gtk_label_set_text(hint, cs("").as_ptr());
                continue;
            }
            gtk_label_set_text(
                hint,
                cs(language::text("Could not display QR code.")).as_ptr(),
            );
        } else {
            gtk_label_set_text(hint, cs(language::text(FORM_ERROR)).as_ptr());
        }
    }
    gtk_widget_destroy(d);
}
