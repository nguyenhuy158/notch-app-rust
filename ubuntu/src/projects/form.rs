use super::*;
use model::optional;
const SPACING: Int = 6;
const BORDER: UInt = 14;
const CENTER: Int = 3;
const FOLDER_ACTION: Int = 2;
const EDITOR_UNSET: &str = "—";
extern "C" {
    fn gtk_dialog_new() -> Obj;
    fn gtk_dialog_get_content_area(d: Obj) -> Obj;
    fn gtk_dialog_add_button(d: Obj, label: Str, response: Int) -> Obj;
    fn gtk_window_set_position(d: Obj, p: Int);
    fn gtk_window_set_transient_for(d: Obj, p: Obj);
    fn gtk_container_set_border_width(w: Obj, v: UInt);
    fn gtk_combo_box_text_new() -> Obj;
    fn gtk_combo_box_text_append(w: Obj, id: Str, label: Str);
    fn gtk_combo_box_set_active_id(w: Obj, id: Str) -> Int;
    fn gtk_combo_box_get_active_id(w: Obj) -> Str;
    fn g_uuid_string_random() -> *mut std::ffi::c_char;
    fn gtk_file_chooser_get_filename(w: Obj) -> *mut std::ffi::c_char;
    fn gtk_widget_get_toplevel(w: Obj) -> Obj;
}
unsafe fn dialog(parent: Obj, title: Words, accept: Words) -> (Obj, Obj) {
    let d = gtk_dialog_new();
    gtk_window_set_transient_for(d, parent);
    gtk_window_set_title(d, cs(tr(title)).as_ptr());
    gtk_window_set_position(d, CENTER);
    gtk_window_set_keep_above(d, TRUE);
    let area = gtk_dialog_get_content_area(d);
    gtk_container_set_border_width(area, BORDER);
    gtk_box_set_spacing(area, SPACING);
    gtk_dialog_add_button(d, cs(tr(("Cancel", "Hủy"))).as_ptr(), CANCEL);
    gtk_dialog_add_button(d, cs(tr(accept)).as_ptr(), ACCEPT);
    (d, area)
}
unsafe fn input(area: Obj, prompt: Words, value: &str) -> Obj {
    let label = gtk_label_new(cs(tr(prompt)).as_ptr());
    gtk_label_set_xalign(label, 0.);
    pack(area, label, false);
    let w = gtk_entry_new();
    gtk_entry_set_placeholder_text(w, cs(tr(prompt)).as_ptr());
    gtk_entry_set_text(w, cs(value).as_ptr());
    pack(area, w, false);
    w
}
unsafe extern "C" fn browse(w: Obj, folder: Obj) {
    let d = gtk_file_chooser_dialog_new(
        cs(tr(("Project folder", "Thư mục dự án"))).as_ptr(),
        gtk_widget_get_toplevel(w),
        FOLDER_ACTION,
        cs(tr(("Cancel", "Hủy"))).as_ptr(),
        CANCEL,
        cs(tr(("Choose folder", "Chọn thư mục"))).as_ptr(),
        ACCEPT,
        null::<std::ffi::c_char>(),
    );
    if gtk_dialog_run(d) == ACCEPT {
        let s = gtk_file_chooser_get_filename(d);
        if !s.is_null() {
            gtk_entry_set_text(folder, s);
            g_free(s.cast());
        }
    }
    gtk_widget_destroy(d);
}
unsafe fn id() -> String {
    let s = g_uuid_string_random();
    let v = CStr::from_ptr(s).to_string_lossy().into_owned();
    g_free(s.cast());
    v
}
unsafe fn change(u: &Ui, p: Option<Project>) {
    let old = p.unwrap_or_default();
    let (d, area) = dialog(
        u.window,
        ("Project details", "Thông tin dự án"),
        ("Save project", "Lưu dự án"),
    );
    let name = input(area, ("Project name", "Tên dự án"), &old.name);
    let prior = path(&old.folder).unwrap_or_default();
    let folder = input(
        area,
        ("Project folder", "Thư mục dự án"),
        &prior.to_string_lossy(),
    );
    let choose = button(area, ("Choose folder…", "Chọn thư mục…"));
    g_signal_connect_data(
        choose,
        cs("clicked").as_ptr(),
        Some(std::mem::transmute::<
            unsafe extern "C" fn(Obj, Obj),
            Callback,
        >(browse)),
        folder,
        None,
        0,
    );
    let editor = gtk_combo_box_text_new();
    gtk_combo_box_text_append(
        editor,
        cs(EDITOR_UNSET).as_ptr(),
        cs(tr(("Choose editor", "Chọn editor"))).as_ptr(),
    );
    for (exe, title) in EDITORS {
        if present(exe) || old.editor_id.as_deref() == Some(exe) {
            gtk_combo_box_text_append(editor, cs(exe).as_ptr(), cs(title).as_ptr());
        }
    }
    if let Some(unknown) = old
        .editor_id
        .as_deref()
        .filter(|s| !EDITORS.iter().any(|(exe, _)| exe == s))
    {
        gtk_combo_box_text_append(editor, cs(unknown).as_ptr(), cs(unknown).as_ptr());
    }
    gtk_combo_box_set_active_id(
        editor,
        cs(old.editor_id.as_deref().unwrap_or(EDITOR_UNSET)).as_ptr(),
    );
    pack(area, editor, false);
    let link = input(
        area,
        ("Project URL", "Liên kết dự án"),
        old.link.as_deref().unwrap_or_default(),
    );
    let task = input(
        area,
        ("Pinned task", "Việc ghim"),
        old.task.as_deref().unwrap_or_default(),
    );
    let task_link = input(
        area,
        ("Task URL", "Liên kết công việc"),
        old.task_link.as_deref().unwrap_or_default(),
    );
    let hint = label(area);
    gtk_widget_show_all(d);
    while gtk_dialog_run(d) == ACCEPT {
        let value = entry(name);
        let f = PathBuf::from(entry(folder));
        let l = optional(&entry(link));
        let t = optional(&entry(task_link));
        if value.is_empty()
            || !f.is_absolute()
            || !f.is_dir()
            || l.iter().chain(t.iter()).any(|s| !web(s))
        {
            gtk_label_set_text(
                hint,
                cs(tr((
                    "Choose an existing folder, enter a project name and use HTTP or HTTPS links.",
                    "Chọn thư mục hiện có, đặt tên dự án và dùng liên kết HTTP hoặc HTTPS.",
                )))
                .as_ptr(),
            );
            continue;
        }
        let Some(uri) = uri(&f) else { continue };
        let raw = gtk_combo_box_get_active_id(editor);
        let selected = if raw.is_null() {
            None
        } else {
            optional(&CStr::from_ptr(raw).to_string_lossy()).filter(|s| s != EDITOR_UNSET)
        };
        let project = Project {
            id: if old.id.is_empty() {
                id()
            } else {
                old.id.clone()
            },
            name: value,
            folder: uri,
            bookmark: if f == prior {
                old.bookmark.clone()
            } else {
                None
            },
            editor_id: selected,
            link: l,
            task: optional(&entry(task)),
            task_link: t,
        };
        let mut rows = u.projects.projects.borrow().clone();
        rows.retain(|p| p.id != project.id);
        *u.projects.selected.borrow_mut() = Some(project.id.clone());
        rows.insert(0, project);
        if u.projects.save(rows) {
            break;
        }
        gtk_label_set_text(
            hint,
            cs(tr(("Could not save the project.", "Không thể lưu dự án."))).as_ptr(),
        );
    }
    gtk_widget_destroy(d);
}
pub(super) unsafe extern "C" fn add(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        change(u, None);
    }
}
pub(super) unsafe extern "C" fn edit(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        if let Some(p) = u.projects.selected() {
            change(u, Some(p));
        }
    }
}
pub(super) unsafe extern "C" fn remove(_: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    let Some(p) = u.projects.selected() else {
        return;
    };
    let (d, area) = dialog(u.window, ("Remove project", "Gỡ dự án"), ("Remove", "Gỡ"));
    let text = label(area);
    gtk_label_set_text(text, cs(&p.name).as_ptr());
    gtk_widget_show_all(d);
    if gtk_dialog_run(d) == ACCEPT {
        let mut rows = u.projects.projects.borrow().clone();
        rows.retain(|v| v.id != p.id);
        u.projects.save(rows);
    }
    gtk_widget_destroy(d);
}
