use super::*;
use crate::media::skin::Skin;
const GUIDE_TITLE: (&str, &str) = ("Set up Notch", "Thiết lập Notch");
const SPACING: Int = 9;
const BORDER: UInt = 20;
const WRAP: Int = 54;
const CENTER: Int = 3;
thread_local! {static WINDOW:Cell<Obj>=const{Cell::new(null_mut())};}
extern "C" {
    fn gtk_dialog_new() -> Obj;
    fn gtk_dialog_get_content_area(d: Obj) -> Obj;
    fn gtk_dialog_add_button(d: Obj, label: Str, response: Int) -> Obj;
    fn gtk_window_set_position(d: Obj, v: Int);
    fn gtk_window_set_transient_for(d: Obj, p: Obj);
    fn gtk_container_set_border_width(w: Obj, p: UInt);
    fn gtk_label_set_line_wrap(w: Obj, b: Int);
    fn gtk_combo_box_text_new() -> Obj;
    fn gtk_combo_box_text_append_text(w: Obj, s: Str);
    fn gtk_combo_box_get_active(w: Obj) -> Int;
    fn gtk_combo_box_set_active(w: Obj, i: Int);
}
fn text((en, vi): (&'static str, &'static str)) -> &'static str {
    if language::vietnamese() {
        vi
    } else {
        en
    }
}
unsafe fn label(area: Obj, words: (&'static str, &'static str)) {
    let item = gtk_label_new(cs(text(words)).as_ptr());
    gtk_label_set_xalign(item, 0.);
    gtk_label_set_line_wrap(item, TRUE);
    gtk_label_set_max_width_chars(item, WRAP);
    pack(area, item, false);
}
unsafe fn button(area: Obj, words: (&'static str, &'static str)) -> Obj {
    let w = gtk_button_new_with_label(cs(text(words)).as_ptr());
    pack(area, w, false);
    w
}
unsafe extern "C" fn style(w: Obj, _: Obj) {
    let index = gtk_combo_box_get_active(w);
    if let Ok(i) = usize::try_from(index) {
        media::skin::choose(i);
    }
}
unsafe extern "C" fn done(d: Obj, response: Int, _: Obj) {
    if response == ACCEPT {
        if !opening::save_choice(COMPLETE, ON) {
            return;
        }
        if let Some(u) = ui() {
            u.welcome.first.set(false);
        }
    }
    gtk_widget_destroy(d);
}
unsafe extern "C" fn destroyed(_: Obj, _: Obj) {
    WINDOW.set(null_mut());
}
pub(super) unsafe extern "C" fn show(_: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    if !WINDOW.get().is_null() {
        gtk_window_present(WINDOW.get());
        return;
    }
    let d = gtk_dialog_new();
    WINDOW.set(d);
    gtk_window_set_title(d, cs(text(GUIDE_TITLE)).as_ptr());
    gtk_window_set_position(d, CENTER);
    gtk_window_set_transient_for(d, u.window);
    let area = gtk_dialog_get_content_area(d);
    gtk_container_set_border_width(area, BORDER);
    gtk_box_set_spacing(area, SPACING);
    label(
        area,
        (
            "Welcome to Notch. You can revisit these steps from Settings.",
            "Chào mừng tới Notch. Có thể mở lại hướng dẫn này trong Cài đặt.",
        ),
    );
    label(area,("Calendar reads accounts configured in GNOME Online Accounts. The camera starts when you open Mirror.","Lịch đọc các tài khoản đã cấu hình trong GNOME Online Accounts. Camera khởi động khi mở tab Gương."));
    label(
        area,
        (
            "Claude Code can display local usage limits through its statusLine setting.",
            "Claude Code có thể hiển thị hạn mức cục bộ bằng cấu hình statusLine.",
        ),
    );
    let ai = button(
        area,
        ("Configure Claude usage…", "Thiết lập mức dùng Claude…"),
    );
    signal!(ai, "clicked", crate::usage::show);
    label(
        area,
        (
            "Player and calendar style",
            "Giao diện trình phát nhạc và lịch",
        ),
    );
    let choices = gtk_combo_box_text_new();
    for skin in Skin::ALL {
        gtk_combo_box_text_append_text(choices, cs(language::text(skin.label())).as_ptr());
    }
    let selected = Skin::ALL
        .iter()
        .position(|s| *s == media::current_skin())
        .unwrap_or_default();
    gtk_combo_box_set_active(choices, selected as Int);
    signal!(choices, "changed", style);
    pack(area, choices, false);
    let login = button(area, ("Biometric unlock…", "Mở khóa sinh trắc học…"));
    signal!(login, "clicked", crate::biometrics::show);
    gtk_dialog_add_button(d, cs(language::text(START)).as_ptr(), ACCEPT);
    signal!(d, "response", done);
    signal!(d, "destroy", destroyed);
    gtk_widget_show_all(d);
    gtk_window_present(d);
}
