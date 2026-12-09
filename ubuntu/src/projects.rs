use super::*;
mod form;
#[path = "../../shared/project_workspaces.rs"]
mod model;
use model::{matches, promote, Project};
use std::{
    cell::RefCell,
    ffi::{CStr, OsStr},
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::Command,
};
pub(crate) const TITLE: &str = "Projects";
pub(super) const SIZE: (Int, Int) = (610, 232);
const STORAGE: &str = "notch/project-workspaces.json";
const GAP: Int = 6;
const LIST_WIDTH: Int = 174;
const INSET: Int = 20;
const WRAP: Int = 36;
const DEFAULT: &str = "gio";
const OPEN: &str = "open";
const EDITORS: [(&str, &str); 4] = [
    ("code", "Visual Studio Code"),
    ("codium", "VSCodium"),
    ("cursor", "Cursor"),
    ("zed", "Zed"),
];
const TERMINALS: [&str; 3] = ["x-terminal-emulator", "gnome-terminal", "kgx"];
const HTTP: &str = "http://";
const HTTPS: &str = "https://";
type Words = (&'static str, &'static str);
fn tr((en, vi): Words) -> &'static str {
    if language::vietnamese() {
        vi
    } else {
        en
    }
}
fn present(exe: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|s| {
        std::env::split_paths(&s).any(|dir| {
            use std::os::unix::fs::PermissionsExt;
            fs::metadata(dir.join(exe))
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
    })
}
fn web(s: &str) -> bool {
    [HTTP, HTTPS].iter().any(|prefix| {
        s.strip_prefix(prefix)
            .is_some_and(|host| !host.is_empty() && !host.starts_with('/'))
    }) && !s.chars().any(char::is_whitespace)
}
extern "C" {
    fn gtk_entry_new() -> Obj;
    fn gtk_entry_set_placeholder_text(w: Obj, s: Str);
    fn gtk_entry_get_text(w: Obj) -> Str;
    fn gtk_entry_set_text(w: Obj, s: Str);
    fn gtk_button_new_with_label(s: Str) -> Obj;
    fn gtk_list_box_new() -> Obj;
    fn gtk_list_box_get_row_at_index(w: Obj, i: Int) -> Obj;
    fn gtk_list_box_select_row(w: Obj, r: Obj);
    fn gtk_list_box_row_get_index(w: Obj) -> Int;
    fn gtk_container_get_children(w: Obj) -> *mut List;
    fn gtk_widget_set_sensitive(w: Obj, on: Int);
    fn gtk_label_set_line_wrap(w: Obj, on: Int);
    fn g_file_new_for_path(path: Str) -> Obj;
    fn g_file_new_for_uri(uri: Str) -> Obj;
    fn g_file_get_path(f: Obj) -> *mut std::ffi::c_char;
    fn g_file_get_uri(f: Obj) -> *mut std::ffi::c_char;
}
fn path(uri: &str) -> Option<PathBuf> {
    unsafe {
        let f = g_file_new_for_uri(cs(uri).as_ptr());
        let raw = g_file_get_path(f);
        g_object_unref(f);
        if raw.is_null() {
            return None;
        }
        let path = OsStr::from_bytes(CStr::from_ptr(raw).to_bytes()).to_owned();
        g_free(raw.cast());
        Some(path.into())
    }
}
fn uri(folder: &Path) -> Option<String> {
    unsafe {
        let raw = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
        let f = g_file_new_for_path(raw.as_ptr());
        let s = g_file_get_uri(f);
        g_object_unref(f);
        if s.is_null() {
            return None;
        }
        let uri = CStr::from_ptr(s).to_string_lossy().into_owned();
        g_free(s.cast());
        Some(uri)
    }
}
fn read() -> io::Result<Vec<Project>> {
    match fs::read(shelf::state_file(STORAGE)?) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}
unsafe fn entry(w: Obj) -> String {
    CStr::from_ptr(gtk_entry_get_text(w))
        .to_string_lossy()
        .trim()
        .to_owned()
}
unsafe fn button(parent: Obj, label: Words) -> Obj {
    let w = gtk_button_new_with_label(cs(tr(label)).as_ptr());
    pack(parent, w, false);
    w
}
unsafe fn label(parent: Obj) -> Obj {
    let w = gtk_label_new(null());
    gtk_label_set_xalign(w, 0.);
    gtk_label_set_line_wrap(w, TRUE);
    gtk_label_set_max_width_chars(w, WRAP);
    pack(parent, w, false);
    w
}
pub(super) struct Panel {
    pub button: Obj,
    root: Obj,
    search: Obj,
    list: Obj,
    title: Obj,
    details: Obj,
    actions: Obj,
    add: Obj,
    message: Obj,
    visited: Cell<bool>,
    rebuilding: Cell<bool>,
    projects: RefCell<Vec<Project>>,
    ids: RefCell<Vec<String>>,
    selected: RefCell<Option<String>>,
    locations: RefCell<std::collections::HashMap<String, fs::File>>,
}
impl Panel {
    pub unsafe fn new(tabs: Obj, root: Obj) -> Self {
        let button_tab = tab_button(tabs, "folder-development-symbolic", TITLE);
        let row = gtk_box_new(HORIZONTAL, GAP);
        name(row, "workspaces");
        gtk_widget_set_margin_start(row, INSET);
        gtk_widget_set_margin_end(row, INSET);
        pack(root, row, true);
        let left = gtk_box_new(VERTICAL, GAP);
        gtk_widget_set_size_request(left, LIST_WIDTH, -1);
        pack(row, left, false);
        let search = gtk_entry_new();
        gtk_entry_set_placeholder_text(search, cs(tr(("Find a project", "Tìm dự án"))).as_ptr());
        pack(left, search, false);
        let list = gtk_list_box_new();
        let scroll = gtk_scrolled_window_new(null_mut(), null_mut());
        gtk_container_add(scroll, list);
        pack(left, scroll, true);
        let add = button(left, ("Add project", "Thêm dự án"));
        signal!(add, "clicked", form::add);
        let right = gtk_box_new(VERTICAL, GAP);
        pack(row, right, true);
        let title = label(right);
        name(title, "project-name");
        let details = label(right);
        let actions = gtk_box_new(VERTICAL, GAP);
        pack(right, actions, false);
        let launch = gtk_box_new(HORIZONTAL, GAP);
        pack(actions, launch, false);
        let editor_button = button(launch, ("Editor", "Editor"));
        signal!(editor_button, "clicked", editor);
        let term = button(launch, ("Terminal", "Terminal"));
        signal!(term, "clicked", terminal);
        let link_button = button(launch, ("Link", "Liên kết"));
        signal!(link_button, "clicked", link);
        let task_button = button(launch, ("Task", "Việc ghim"));
        signal!(task_button, "clicked", task);
        let manage = gtk_box_new(HORIZONTAL, GAP);
        pack(actions, manage, false);
        let edit = button(manage, ("Edit", "Sửa"));
        signal!(edit, "clicked", form::edit);
        let remove = button(manage, ("Remove", "Gỡ"));
        signal!(remove, "clicked", form::remove);
        let message = label(right);
        signal!(search, "changed", filter);
        signal!(list, "row-selected", selected);
        signal!(list, "row-activated", activate);
        Self {
            button: button_tab,
            root: row,
            search,
            list,
            title,
            details,
            actions,
            add,
            message,
            visited: Cell::new(false),
            rebuilding: Cell::new(false),
            projects: Default::default(),
            ids: Default::default(),
            selected: Default::default(),
            locations: Default::default(),
        }
    }
    fn selected(&self) -> Option<Project> {
        let choice = self.selected.borrow();
        self.projects
            .borrow()
            .iter()
            .find(|p| Some(&p.id) == choice.as_ref())
            .cloned()
    }
    unsafe fn say(&self, s: Words) {
        gtk_label_set_text(self.message, cs(tr(s)).as_ptr());
    }
    pub unsafe fn display(&self, on: bool) {
        gtk_widget_set_visible(self.root, on as Int);
        shelf_ui::class(self.button, "selected", on);
        if !on {
            self.visited.set(false);
            return;
        }
        if self.visited.replace(true) {
            return;
        }
        match read() {
            Ok(rows) => {
                self.restore_locations(rows);
                gtk_widget_set_sensitive(self.add, TRUE);
                self.refresh();
            }
            Err(_) => {
                gtk_widget_set_sensitive(self.add, FALSE);
                gtk_widget_hide(self.actions);
                self.say((
                    "Could not read saved projects.",
                    "Không thể đọc danh sách dự án.",
                ));
            }
        }
    }
    fn restore_locations(&self, mut rows: Vec<Project>) {
        use std::os::{
            fd::AsRawFd,
            unix::fs::{MetadataExt, OpenOptionsExt},
        };
        let mut handles = self.locations.borrow_mut();
        handles.retain(|id, _| rows.iter().any(|p| &p.id == id));
        let mut changed = false;
        for p in &mut rows {
            let Some(original) = path(&p.folder) else {
                continue;
            };
            if let Some(handle) = handles.get(&p.id) {
                if let Ok(actual) = fs::read_link(format!("/proc/self/fd/{}", handle.as_raw_fd())) {
                    let same = handle
                        .metadata()
                        .ok()
                        .zip(fs::metadata(&actual).ok())
                        .is_some_and(|(a, b)| a.dev() == b.dev() && a.ino() == b.ino());
                    if same && !original.exists() && actual != original {
                        if let Some(uri) = uri(&actual) {
                            p.folder = uri;
                            changed = true;
                        }
                    }
                }
            }
            if let Some(actual) = path(&p.folder) {
                if let Ok(handle) = fs::File::options()
                    .read(true)
                    .custom_flags(libc::O_PATH | libc::O_DIRECTORY)
                    .open(actual)
                {
                    handles.insert(p.id.clone(), handle);
                }
            }
        }
        if changed {
            if let Ok(saved) = serde_json::to_string(&rows) {
                opening::save_choice(STORAGE, &saved);
            }
        }
        *self.projects.borrow_mut() = rows;
    }
    unsafe fn save(&self, rows: Vec<Project>) -> bool {
        let ok = serde_json::to_string(&rows).is_ok_and(|s| opening::save_choice(STORAGE, &s));
        if ok {
            self.restore_locations(rows);
            self.refresh();
        } else {
            self.say(("Could not save projects.", "Không thể lưu dự án."));
        }
        ok
    }
    unsafe fn refresh(&self) {
        self.rebuilding.set(true);
        let head = gtk_container_get_children(self.list);
        let mut node = head;
        while let Some(n) = node.as_ref() {
            gtk_widget_destroy(n.data);
            node = n.next;
        }
        g_list_free(head);
        let q = entry(self.search);
        let mut ids = Vec::new();
        for p in self.projects.borrow().iter() {
            let f = path(&p.folder).unwrap_or_default();
            if !matches(p, &f.to_string_lossy(), &q) {
                continue;
            }
            let l = gtk_label_new(cs(&p.name).as_ptr());
            gtk_label_set_xalign(l, 0.);
            gtk_container_add(self.list, l);
            ids.push(p.id.clone());
        }
        let index = self
            .selected
            .borrow()
            .as_ref()
            .and_then(|id| ids.iter().position(|v| v == id))
            .unwrap_or(0);
        *self.selected.borrow_mut() = ids.get(index).cloned();
        *self.ids.borrow_mut() = ids;
        gtk_widget_show_all(self.list);
        gtk_list_box_select_row(
            self.list,
            gtk_list_box_get_row_at_index(self.list, index as Int),
        );
        self.rebuilding.set(false);
        self.detail();
    }
    unsafe fn detail(&self) {
        let p = self.selected();
        gtk_widget_set_visible(self.actions, p.is_some() as Int);
        let (name, detail) = match p {
            None => (
                tr(("No matching projects", "Chưa có dự án phù hợp")).into(),
                String::new(),
            ),
            Some(p) => {
                let mut parts = vec![path(&p.folder).unwrap_or_default().display().to_string()];
                parts.extend(p.task);
                parts.extend(p.link);
                (p.name, parts.join("\n"))
            }
        };
        gtk_label_set_text(self.title, cs(&name).as_ptr());
        gtk_label_set_text(self.details, cs(&detail).as_ptr());
        gtk_label_set_text(self.message, cs("").as_ptr());
    }
}
unsafe extern "C" fn filter(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        u.projects.refresh();
    }
}
unsafe extern "C" fn selected(_: Obj, row: Obj, _: Obj) {
    let Some(u) = ui() else { return };
    if row.is_null() || u.projects.rebuilding.get() {
        return;
    }
    let i = gtk_list_box_row_get_index(row);
    *u.projects.selected.borrow_mut() = u.projects.ids.borrow().get(i as usize).cloned();
    u.projects.detail();
}
enum Target {
    Editor,
    Terminal,
    Link,
    Task,
}
unsafe fn launch(target: Target) {
    let Some(u) = ui() else { return };
    let panel = &u.projects;
    let Some(p) = panel.selected() else { return };
    let folder = path(&p.folder);
    if matches!(target, Target::Editor | Target::Terminal)
        && !folder.as_deref().is_some_and(Path::is_dir)
    {
        panel.say((
            "Project folder is missing. Update its location in Edit.",
            "Thiếu thư mục dự án. Cập nhật vị trí trong mục Sửa.",
        ));
        return;
    }
    let mut cmd = match target {
        Target::Editor => {
            let Some(exe) = p
                .editor_id
                .as_ref()
                .filter(|e| EDITORS.iter().any(|(s, _)| s == e) && present(e))
            else {
                panel.say((
                    "Choose an installed editor in Edit.",
                    "Chọn editor đã cài trong mục Sửa.",
                ));
                return;
            };
            let mut c = Command::new(exe);
            c.arg(folder.unwrap_or_default());
            c
        }
        Target::Terminal => {
            let Some(exe) = TERMINALS.iter().find(|s| present(s)) else {
                panel.say(("No terminal available.", "Chưa có Terminal."));
                return;
            };
            let mut c = Command::new(exe);
            c.current_dir(folder.unwrap_or_default());
            c
        }
        Target::Link | Target::Task => {
            let link = if matches!(target, Target::Link) {
                p.link.as_deref()
            } else {
                p.task_link.as_deref()
            };
            let Some(s) = link.filter(|s| web(s)) else {
                panel.say((
                    "Add a web link in Edit.",
                    "Thêm liên kết web trong mục Sửa.",
                ));
                return;
            };
            let mut c = Command::new(DEFAULT);
            c.arg(OPEN).arg(s);
            c
        }
    };
    let Ok(mut child) = cmd.spawn() else {
        panel.say((
            "Could not open the project destination.",
            "Không thể mở đích của dự án.",
        ));
        return;
    };
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    let mut rows = panel.projects.borrow().clone();
    promote(&mut rows, &p.id);
    panel.save(rows);
}
unsafe extern "C" fn editor(_: Obj, _: Obj) {
    launch(Target::Editor);
}
unsafe extern "C" fn terminal(_: Obj, _: Obj) {
    launch(Target::Terminal);
}
unsafe extern "C" fn link(_: Obj, _: Obj) {
    launch(Target::Link);
}
unsafe extern "C" fn task(_: Obj, _: Obj) {
    launch(Target::Task);
}
unsafe extern "C" fn activate(_: Obj, _: Obj, _: Obj) {
    launch(Target::Editor);
}
