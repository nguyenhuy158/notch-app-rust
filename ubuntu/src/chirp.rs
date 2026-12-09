mod account;
mod art;
use art::Art;
#[path = "../../shared/chirp.rs"]
mod model;
use crate::{gtk::*, language, pack, ui, Tab};
use account::{Action, View, Worker};
use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    ptr::null,
    time::Instant,
};

const TITLE: &str = "Chirp";
const ACCOUNT: &str = "Chirp account";
const GAP: Int = 6;
const OPEN: (Int, Int) = (520, 240);
const BUTTON_FILE: &str = "notch/chirp-button";
const OFF: &str = "off";
const ON: &str = "on";
const WEB_SETTINGS: &str = "/settings";
const CONNECT: &str = "Connect";
const DISCONNECT: &str = "Disconnect";
const SYNC: &str = "Sync now";
const FLIP: &str = "Show meaning";
const FORGOT: &str = "Forgot";
const REMEMBERED: &str = "Remembered";
const SHOW_WING: &str = "Show card count on the closed notch";
const REACTION: std::time::Duration = std::time::Duration::from_millis(1200);
const SHOW_BUTTON: &str = "Show review button";
const SERVER: &str = "Server address";
const TOKEN: &str = "Paste token";
const OPEN_SITE: &str = "Open Chirp";
const ADVANCED: &str = "Advanced";
const BACK: &str = "Review";
const CONTROL: &str = "chirp-control";
const MAX_TEXT: Int = 80;

extern "C" {
    fn gtk_entry_new() -> Obj;
    fn gtk_entry_set_visibility(w: Obj, shown: Int);
    fn gtk_entry_get_text(w: Obj) -> Str;
    fn gtk_entry_set_text(w: Obj, text: Str);
    fn gtk_entry_set_placeholder_text(w: Obj, text: Str);
    fn gtk_button_set_label(w: Obj, text: Str);
    fn gtk_widget_set_sensitive(w: Obj, b: Int);
    fn gtk_progress_bar_new() -> Obj;
    fn gtk_progress_bar_set_fraction(w: Obj, n: f64);
    fn gtk_expander_new(text: Str) -> Obj;
    fn gtk_expander_set_label(w: Obj, text: Str);
    fn gtk_check_button_new() -> Obj;
    fn gtk_toggle_button_get_active(w: Obj) -> Int;
    fn gtk_toggle_button_set_active(w: Obj, b: Int);
    fn gtk_label_set_line_wrap(w: Obj, b: Int);
    fn gtk_label_set_lines(w: Obj, b: Int);
    fn g_idle_add(f: Idle, data: Obj) -> UInt;
    fn g_date_time_new_now_utc() -> Obj;
    fn g_date_time_format_iso8601(d: Obj) -> *mut std::ffi::c_char;
    fn g_date_time_unref(d: Obj);
}

fn tr<'a>(en: &'a str, vi: &'a str) -> &'a str {
    if language::vietnamese() {
        vi
    } else {
        en
    }
}
fn label(key: &str) -> &str {
    match key {
        ACCOUNT => tr(ACCOUNT, "Tài khoản Chirp"),
        CONNECT => tr(CONNECT, "Kết nối"),
        DISCONNECT => tr(DISCONNECT, "Ngắt kết nối"),
        SYNC => tr(SYNC, "Đồng bộ ngay"),
        FLIP => tr(FLIP, "Xem nghĩa"),
        FORGOT => tr(FORGOT, "Quên"),
        REMEMBERED => tr(REMEMBERED, "Nhớ"),
        SHOW_WING => tr(SHOW_WING, "Hiện số thẻ trên notch thu gọn"),
        SHOW_BUTTON => tr(SHOW_BUTTON, "Hiện nút ôn từ"),
        SERVER => tr(SERVER, "Địa chỉ máy chủ"),
        TOKEN => tr(TOKEN, "Dán token"),
        OPEN_SITE => tr(OPEN_SITE, "Mở Chirp"),
        ADVANCED => tr(ADVANCED, "Nâng cao"),
        BACK => tr(BACK, "Ôn từ"),
        _ => key,
    }
}
unsafe fn set(w: Obj, s: &str) {
    gtk_label_set_text(w, cs(s).as_ptr())
}
unsafe fn text(parent: Obj, id: &str) -> Obj {
    let w = gtk_label_new(null());
    crate::name(w, id);
    gtk_label_set_ellipsize(w, ELLIPSIZE_END);
    gtk_label_set_max_width_chars(w, MAX_TEXT);
    pack(parent, w, false);
    w
}
unsafe fn row(parent: Obj) -> Obj {
    let w = gtk_box_new(HORIZONTAL, GAP);
    pack(parent, w, false);
    w
}
unsafe fn button(parent: Obj, key: &'static str, cb: unsafe extern "C" fn(Obj, Obj)) -> Obj {
    let b = gtk_button_new();
    crate::name(b, CONTROL);
    gtk_button_set_label(b, cs(label(key)).as_ptr());
    signal!(b, "clicked", cb);
    pack(parent, b, false);
    b
}
unsafe fn entry(w: Obj) -> String {
    CStr::from_ptr(gtk_entry_get_text(w))
        .to_string_lossy()
        .into_owned()
}

pub(super) struct Panel {
    root: Obj,
    pub button: Obj,
    header: Obj,
    logo: Obj,
    pet: Obj,
    wing_check: Obj,
    reaction: Cell<Option<(Art, Instant)>>,
    counter: Obj,
    bar: Obj,
    gear: Obj,
    settings: Obj,
    form: Obj,
    token: Obj,
    url: Obj,
    adv: Obj,
    connect: Obj,
    website: Obj,
    connected: Obj,
    server: Obj,
    sync: Obj,
    disconnect: Obj,
    check: Obj,
    back: Obj,
    review: Obj,
    face: Obj,
    controls: Obj,
    word: Obj,
    example: Obj,
    meaning: Obj,
    tags: Obj,
    flip: Obj,
    forgot: Obj,
    remembered: Obj,
    message: Obj,
    view: RefCell<View>,
    worker: Worker,
    busy: Cell<bool>,
    account: Cell<bool>,
    flipped: Cell<bool>,
    since: Cell<Instant>,
    done: Cell<u32>,
    show_button: Cell<bool>,
}
impl Panel {
    pub(super) unsafe fn new(root: Obj, tabs: Obj) -> Self {
        let tab = crate::tab_button(tabs, "accessories-dictionary-symbolic", TITLE);
        gtk_button_set_image(tab, art::image(Art::Empty));
        let panel = gtk_box_new(VERTICAL, GAP);
        crate::name(panel, "chirp");
        pack(root, panel, true);
        let head = row(panel);
        let logo = art::image(Art::Empty);
        pack(head, logo, false);
        let header = text(head, "chirp-title");
        let bar = gtk_progress_bar_new();
        pack(head, bar, true);
        let counter = text(head, "chirp-count");
        let gear = button(head, ACCOUNT, settings);
        let setup = gtk_box_new(VERTICAL, GAP);
        pack(panel, setup, true);
        let form = gtk_box_new(VERTICAL, GAP);
        pack(setup, form, true);
        let login = row(form);
        let token = gtk_entry_new();
        crate::info(token, TOKEN);
        gtk_entry_set_visibility(token, FALSE);
        pack(login, token, true);
        let connect = button(login, CONNECT, connect);
        signal!(token, "activate", submit);
        let advanced = gtk_expander_new(cs(label(ADVANCED)).as_ptr());
        pack(form, advanced, false);
        let url = gtk_entry_new();
        crate::info(url, SERVER);
        gtk_entry_set_text(url, cs(model::DEFAULT_URL).as_ptr());
        gtk_container_add(advanced, url);
        let website = button(form, OPEN_SITE, website);
        let connected = gtk_box_new(VERTICAL, GAP);
        pack(setup, connected, true);
        let server = text(connected, "chirp-server");
        let actions = row(connected);
        let sync = button(actions, SYNC, sync);
        let disconnect = button(actions, DISCONNECT, disconnect);
        let back = button(actions, BACK, back);
        let check = gtk_check_button_new();
        pack(connected, check, false);
        let enabled = crate::shelf::state_file(BUTTON_FILE)
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map_or(true, |s| s.trim() != OFF);
        gtk_toggle_button_set_active(check, enabled as Int);
        signal!(check, "toggled", toggle);
        let wing_check = gtk_check_button_new();
        pack(connected, wing_check, false);
        signal!(wing_check, "toggled", toggle_wing);
        let review = gtk_box_new(VERTICAL, GAP);
        pack(panel, review, true);
        let face_row = gtk_box_new(HORIZONTAL, GAP);
        pack(review, face_row, true);
        let pet = art::image(Art::Think);
        pack(face_row, pet, false);
        let face = gtk_button_new();
        crate::name(face, "chirp-card");
        signal!(face, "clicked", flip);
        pack(face_row, face, true);
        let words = gtk_box_new(VERTICAL, GAP);
        gtk_container_add(face, words);
        let tags = text(words, "chirp-tags");
        let word = text(words, "chirp-word");
        let example = text(words, "chirp-example");
        gtk_label_set_line_wrap(example, TRUE);
        gtk_label_set_lines(example, 2);
        let meaning = text(words, "chirp-meaning");
        let controls = row(review);
        let flip = button(controls, FLIP, flip);
        let forgot = button(controls, FORGOT, answer);
        let remembered = button(controls, REMEMBERED, answer);
        let message = text(panel, "chirp-status");
        Self {
            root: panel,
            button: tab,
            header,
            logo,
            pet,
            wing_check,
            reaction: Cell::new(None),
            counter,
            bar,
            gear,
            settings: setup,
            form,
            token,
            url,
            adv: advanced,
            connect,
            website,
            connected,
            server,
            sync,
            disconnect,
            check,
            back,
            review,
            face,
            controls,
            word,
            example,
            meaning,
            tags,
            flip,
            forgot,
            remembered,
            message,
            view: RefCell::default(),
            worker: account::start(),
            busy: Cell::new(false),
            account: Cell::new(false),
            flipped: Cell::default(),
            since: Cell::new(Instant::now()),
            done: Cell::default(),
            show_button: Cell::new(enabled),
        }
    }
    pub(super) fn review(&self) {
        self.account.set(false)
    }
    pub(super) fn size(&self) -> (Int, Int) {
        OPEN
    }
    pub(super) unsafe fn display(&self, on: bool) {
        gtk_widget_set_visible(self.root, on as Int);
        if on {
            self.render()
        } else {
            self.done.set(0)
        }
        self.nav()
    }
    unsafe fn nav(&self) {
        gtk_widget_set_visible(
            self.button,
            (self.show_button.get() && self.view.borrow().base.is_some()) as Int,
        )
    }
    unsafe fn render(&self) {
        let v = self.view.borrow();
        let connected = v.base.is_some();
        let settings = self.account.get() || !connected;
        let card = v.offline.cards.first();
        let busy = self.busy.get();
        let face = connected && !settings && card.is_some();
        let turned = self.flipped.get();
        for (widget, show) in [
            (self.settings, settings),
            (self.form, !connected),
            (self.connected, connected),
            (self.review, connected && !settings),
            (self.face, face),
            (self.controls, face),
            (self.gear, !settings),
            (self.bar, face),
            (self.counter, !settings && connected),
            (self.flip, !turned),
            (self.forgot, turned),
            (self.remembered, turned),
            (self.meaning, turned),
        ] {
            gtk_widget_set_visible(widget, show as Int)
        }
        for (w, key) in [
            (self.gear, ACCOUNT),
            (self.connect, CONNECT),
            (self.disconnect, DISCONNECT),
            (self.sync, SYNC),
            (self.check, SHOW_BUTTON),
            (self.wing_check, SHOW_WING),
            (self.website, OPEN_SITE),
            (self.flip, FLIP),
            (self.forgot, FORGOT),
            (self.remembered, REMEMBERED),
            (self.back, BACK),
        ] {
            gtk_button_set_label(w, cs(label(key)).as_ptr())
        }
        for w in [
            self.connect,
            self.disconnect,
            self.sync,
            self.forgot,
            self.remembered,
        ] {
            gtk_widget_set_sensitive(w, (!busy) as Int);
        }
        gtk_entry_set_placeholder_text(self.token, cs(label(TOKEN)).as_ptr());
        gtk_entry_set_placeholder_text(self.url, cs(label(SERVER)).as_ptr());
        gtk_expander_set_label(self.adv, cs(label(ADVANCED)).as_ptr());
        set(
            self.header,
            if settings {
                label(ACCOUNT)
            } else {
                label(BACK)
            },
        );
        set(self.server, v.base.as_deref().unwrap_or_default());
        let due = v.offline.summary.as_ref().map_or(0, |s| s.due);
        art::set(self.logo, if due > 0 { Art::Due } else { Art::Empty });
        gtk_toggle_button_set_active(self.wing_check, crate::opening::has_chirp_wing() as Int);
        let pose = self
            .reaction
            .get()
            .filter(|(_, start)| start.elapsed() < REACTION)
            .map(|(pose, _)| pose)
            .unwrap_or(if !connected {
                Art::Sleep
            } else if card.is_none() {
                Art::Yay
            } else if turned {
                Art::Card
            } else {
                Art::Think
            });
        art::set(self.pet, pose);
        let count = v.offline.cards.len();
        let streak = v.offline.summary.as_ref().map_or(0, |s| s.streak);
        let remaining = if language::vietnamese() {
            format!("còn {count}")
        } else {
            format!("{count} left")
        };
        set(
            self.counter,
            &if streak == 0 {
                remaining
            } else {
                if language::vietnamese() {
                    format!("{remaining} · {streak} ngày")
                } else {
                    format!("{remaining} · {streak}-day streak")
                }
            },
        );
        let total = self.done.get() as usize + count;
        gtk_progress_bar_set_fraction(
            self.bar,
            if total == 0 {
                0.
            } else {
                self.done.get() as f64 / total as f64
            },
        );
        if let Some(c) = card {
            set(
                self.word,
                &format!("{}   {}", c.lemma, c.ipa.as_deref().unwrap_or_default()),
            );
            set(self.example, c.sentence.as_deref().unwrap_or_default());
            set(self.meaning, &c.meaning_vi);
            set(
                self.tags,
                &[
                    c.stage_label.as_deref().unwrap_or_default(),
                    if c.hard == Some(true) {
                        tr("Hard", "Khó")
                    } else {
                        ""
                    },
                ]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            );
        }
        let queued = v.offline.queue.len();
        let status = if busy {
            tr("Working…", "Đang xử lý…").into()
        } else if !settings && count == 0 && queued > 0 {
            if language::vietnamese() {
                format!("Đã ôn xong. Còn {queued} kết quả chờ đồng bộ.")
            } else {
                format!("All done. {queued} results are waiting to sync.")
            }
        } else if !v.message.is_empty() {
            let msg = v.message.as_str();
            if (msg == "Could not reach Chirp." || msg.starts_with("Chirp returned HTTP 5"))
                && connected
            {
                tr(
                    "Chirp is offline. Saved cards are available.",
                    "Chirp đang ngoại tuyến. Có thể ôn các thẻ đã lưu.",
                )
                .into()
            } else if language::vietnamese() {
                match msg {
                    "The token is invalid or revoked." | "Invalid Chirp token." => {
                        "Token Chirp không hợp lệ hoặc đã bị thu hồi.".to_owned()
                    }
                    "Could not access the desktop keyring."
                    | "The saved Chirp token is unavailable." => {
                        "Không thể truy cập token trong khoá bí mật của máy.".to_owned()
                    }
                    "Could not save Chirp data." | "Could not read saved cards." => {
                        "Không thể đọc hoặc ghi dữ liệu ôn tập trên máy.".to_owned()
                    }
                    "Enter an HTTPS server address (HTTP is allowed on localhost)." => {
                        "Nhập địa chỉ HTTPS, hoặc HTTP trên localhost.".to_owned()
                    }
                    "Invalid Chirp response."
                    | "Invalid server response."
                    | "Invalid HTTP status." => {
                        "Máy chủ Chirp trả về dữ liệu không hợp lệ.".to_owned()
                    }
                    s if s.starts_with("Chirp returned HTTP ") => {
                        s.replace("Chirp returned HTTP ", "Chirp trả về HTTP ")
                    }
                    _ => "Không thể kết nối với Chirp.".to_owned(),
                }
            } else {
                msg.to_owned()
            }
        } else if !settings && count == 0 {
            tr("No cards due. Nice work!", "Hết thẻ cần ôn. Giỏi lắm!").into()
        } else if settings && connected {
            let mut detail = if language::vietnamese() {
                format!("{due} thẻ đến hạn · Chuỗi {streak} ngày")
            } else {
                format!("{due} due · {streak}-day streak")
            };
            if let Some(epoch) = v.synced {
                let stamp = epoch as libc::time_t;
                let mut local = std::mem::MaybeUninit::<libc::tm>::uninit();
                if !libc::localtime_r(&stamp, local.as_mut_ptr()).is_null() {
                    let t = local.assume_init();
                    detail.push_str(&format!(
                        " · {} {:02}:{:02}",
                        tr("Synced", "Đồng bộ"),
                        t.tm_hour,
                        t.tm_min
                    ));
                }
            }
            detail
        } else if settings && !connected {
            tr(
                "Get a token in Chirp → Settings → Connect Roost.",
                "Lấy token ở Chirp → Cài đặt → Kết nối Roost.",
            )
            .into()
        } else {
            String::new()
        };
        set(self.message, &status);
        gtk_widget_set_visible(self.message, (!status.is_empty()) as Int);
    }
    unsafe fn send(&self, a: Action) {
        if self.worker.send(a).is_ok() {
            self.busy.set(true);
            self.render()
        }
    }
}

fn panel() -> Option<&'static Panel> {
    ui().map(|u| &u.chirp)
}
unsafe extern "C" fn received(data: Obj) -> Int {
    let v = *Box::from_raw(data.cast::<View>());
    if let Some(p) = panel() {
        let old = p.view.borrow();
        let id = |s: &View| s.offline.cards.first().map(|c| c.card_id);
        if id(&v) != id(&old) {
            p.flipped.set(false);
            p.since.set(Instant::now());
        }
        if old.base.is_none() && v.base.is_some() {
            p.account.set(false);
        }
        drop(old);
        *p.view.borrow_mut() = v;
        p.busy.set(false);
        p.nav();
        p.render();
        crate::media::wings::refresh_chirp();
    }
    FALSE
}
fn deliver(v: View) {
    unsafe {
        g_idle_add(received, Box::into_raw(Box::new(v)).cast());
    }
}
pub(crate) unsafe fn language_changed() {
    if let Some(p) = panel() {
        p.render()
    }
}
pub(crate) fn wing() -> Option<(u32, u32)> {
    panel().and_then(|p| {
        p.view
            .borrow()
            .offline
            .summary
            .as_ref()
            .map(|s| (s.due, s.streak))
    })
}
pub(super) unsafe fn network_back() {
    if let Some(p) = panel() {
        if p.view.borrow().base.is_some() && !p.busy.get() {
            p.send(Action::Sync)
        }
    }
}
pub(super) unsafe extern "C" fn settings(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        u.chirp.account.set(true);
        crate::select_tab(u, Tab::Chirp)
    }
}
unsafe extern "C" fn back(_: Obj, _: Obj) {
    if let Some(p) = panel() {
        p.account.set(false);
        p.render()
    }
}
unsafe extern "C" fn connect(_: Obj, _: Obj) {
    if let Some(p) = panel() {
        let token = entry(p.token);
        if token.trim().is_empty() {
            return;
        }
        gtk_entry_set_text(p.token, cs("").as_ptr());
        p.send(Action::Connect(
            entry(p.url).trim().to_owned(),
            token.trim().to_owned(),
        ))
    }
}
unsafe extern "C" fn submit(_: Obj, _: Obj) {
    connect(std::ptr::null_mut(), std::ptr::null_mut())
}
unsafe extern "C" fn disconnect(_: Obj, _: Obj) {
    if let Some(p) = panel() {
        p.send(Action::Disconnect)
    }
}
unsafe extern "C" fn sync(_: Obj, _: Obj) {
    if let Some(p) = panel() {
        p.send(Action::Sync)
    }
}
unsafe extern "C" fn flip(_: Obj, _: Obj) {
    if let Some(p) = panel() {
        p.flipped.set(!p.flipped.get());
        p.render()
    }
}
unsafe extern "C" fn toggle(widget: Obj, _: Obj) {
    if let Some(p) = panel() {
        let on = gtk_toggle_button_get_active(widget) != FALSE;
        if p.show_button.get() != on {
            if crate::opening::save_choice(BUTTON_FILE, if on { ON } else { OFF }) {
                p.show_button.set(on);
                p.nav()
            } else {
                gtk_toggle_button_set_active(widget, p.show_button.get() as Int)
            }
        }
    }
}
unsafe extern "C" fn website(_: Obj, _: Obj) {
    if let Some(p) = panel() {
        if let Ok(url) = model::endpoint(&entry(p.url), WEB_SETTINGS) {
            g_app_info_launch_default_for_uri(
                cs(&url).as_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
    }
}
unsafe extern "C" fn answer(widget: Obj, _: Obj) {
    if let Some(p) = panel() {
        if p.busy.get() || !p.flipped.get() {
            return;
        }
        let Some(id) = p.view.borrow().offline.cards.first().map(|c| c.card_id) else {
            return;
        };
        let now = g_date_time_new_now_utc();
        let stamp = g_date_time_format_iso8601(now);
        let date = CStr::from_ptr(stamp).to_string_lossy().into_owned();
        g_free(stamp.cast());
        g_date_time_unref(now);
        let seconds = p.since.get().elapsed().as_secs().min(u32::MAX as u64) as u32;
        p.done.set(p.done.get() + 1);
        p.reaction.set(Some((
            if widget == p.remembered {
                Art::Yay
            } else {
                Art::Oops
            },
            Instant::now(),
        )));
        g_timeout_add(
            REACTION.as_millis() as UInt,
            end_reaction,
            std::ptr::null_mut(),
        );
        p.send(Action::Answer(id, widget == p.remembered, date, seconds))
    }
}

unsafe extern "C" fn end_reaction(_: Obj) -> Int {
    if let Some(p) = panel() {
        p.render()
    }
    FALSE
}
unsafe extern "C" fn toggle_wing(w: Obj, _: Obj) {
    let on = gtk_toggle_button_get_active(w) != FALSE;
    if on != crate::opening::has_chirp_wing() {
        crate::opening::set_chirp_wing(on);
    }
}
pub(crate) unsafe fn wing_mark() -> Obj {
    art::image(Art::Due)
}
pub(crate) unsafe fn mark_due(w: Obj, due: u32) {
    art::set(w, if due > 0 { Art::Due } else { Art::Empty })
}
