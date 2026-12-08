use super::{dates::Date, meeting, Event};
use crate::gtk::{cs, g_list_free, g_object_unref, List, Obj, Str, TRUE};
use std::{ffi::CStr, ptr::null_mut};
#[link(name = "gio-2.0")]
extern "C" {
    fn g_cancellable_new() -> Obj;
    fn g_cancellable_cancel(cancel: Obj);
    fn g_cancellable_is_cancelled(cancel: Obj) -> i32;
}
pub(super) struct Cancellation(Obj);
unsafe impl Send for Cancellation {}
unsafe impl Sync for Cancellation {}
impl Cancellation {
    pub fn new() -> Self {
        Self(unsafe { g_cancellable_new() })
    }
    pub fn cancel(&self) {
        unsafe { g_cancellable_cancel(self.0) }
    }
}
impl Drop for Cancellation {
    fn drop(&mut self) {
        unsafe { g_object_unref(self.0) }
    }
}
const EVENTS: i32 = 0;
const CONNECT_SECONDS: u32 = 3;
const CALENDAR_EXTENSION: &str = "Calendar";
type Instance = unsafe extern "C" fn(Obj, Obj, Obj, Obj, Obj, *mut Obj) -> i32;
#[link(name = "edataserver-1.2")]
extern "C" {
    fn e_source_registry_new_sync(cancel: Obj, error: *mut Obj) -> Obj;
    fn e_source_registry_list_enabled(registry: Obj, extension: Str) -> *mut List;
}
#[link(name = "ecal-2.0")]
extern "C" {
    fn e_cal_client_connect_sync(
        source: Obj,
        kind: i32,
        wait: u32,
        cancel: Obj,
        err: *mut Obj,
    ) -> Obj;
    fn e_cal_client_set_default_timezone(client: Obj, zone: Obj);
    fn e_cal_client_generate_instances_sync(
        client: Obj,
        start: i64,
        end: i64,
        cancel: Obj,
        callback: Instance,
        data: Obj,
    );
}
#[link(name = "ical-glib")]
extern "C" {
    fn i_cal_timezone_get_builtin_timezone(location: Str) -> Obj;
    fn i_cal_time_get_timezone(time: Obj) -> Obj;
    fn i_cal_time_is_date(time: Obj) -> i32;
    fn i_cal_time_as_timet_with_zone(time: Obj, zone: Obj) -> i64;
    fn i_cal_time_get_year(time: Obj) -> i32;
    fn i_cal_time_get_month(time: Obj) -> i32;
    fn i_cal_time_get_day(time: Obj) -> i32;
    fn i_cal_time_get_hour(time: Obj) -> i32;
    fn i_cal_time_get_minute(time: Obj) -> i32;
    fn i_cal_time_get_second(time: Obj) -> i32;
    fn i_cal_component_get_summary(comp: Obj) -> Str;
    fn i_cal_component_get_location(comp: Obj) -> Str;
    fn i_cal_component_get_description(comp: Obj) -> Str;
    fn i_cal_component_get_dtstart(comp: Obj) -> Obj;
    fn i_cal_component_get_first_property(comp: Obj, kind: i32) -> Obj;
    fn i_cal_property_kind_from_string(s: Str) -> i32;
    fn i_cal_property_get_url(prop: Obj) -> Str;
}
unsafe fn string(raw: Str) -> String {
    if raw.is_null() {
        String::new()
    } else {
        CStr::from_ptr(raw).to_string_lossy().into_owned()
    }
}
unsafe fn timestamp(time: Obj, all_day: bool) -> Option<i64> {
    if time.is_null() {
        return None;
    }
    let zone = i_cal_time_get_timezone(time);
    if !all_day && !zone.is_null() {
        return Some(i_cal_time_as_timet_with_zone(time, zone));
    }
    let (h, m, s) = if all_day {
        (0, 0, 0)
    } else {
        (
            i_cal_time_get_hour(time),
            i_cal_time_get_minute(time),
            i_cal_time_get_second(time),
        )
    };
    Date::local(
        i_cal_time_get_year(time),
        i_cal_time_get_month(time),
        i_cal_time_get_day(time),
        h,
        m,
        s,
    )
    .map(|d| d.unix())
}
unsafe extern "C" fn collect(
    comp: Obj,
    start: Obj,
    end: Obj,
    data: Obj,
    _: Obj,
    _: *mut Obj,
) -> i32 {
    let dt = i_cal_component_get_dtstart(comp);
    let all_day = !dt.is_null() && i_cal_time_is_date(dt) != 0;
    if !dt.is_null() {
        g_object_unref(dt);
    }
    let (Some(start), Some(end)) = (timestamp(start, all_day), timestamp(end, all_day)) else {
        return TRUE;
    };
    let prop = i_cal_component_get_first_property(
        comp,
        i_cal_property_kind_from_string(cs("URL").as_ptr()),
    );
    let url = if prop.is_null() {
        String::new()
    } else {
        let url = string(i_cal_property_get_url(prop));
        g_object_unref(prop);
        url
    };
    let join = [
        url,
        string(i_cal_component_get_location(comp)),
        string(i_cal_component_get_description(comp)),
    ]
    .iter()
    .find_map(|s| meeting(s));
    let title = string(i_cal_component_get_summary(comp));
    (*data.cast::<Vec<Event>>()).push(Event {
        title,
        join,
        start,
        end,
        all_day,
    });
    TRUE
}
pub(super) fn load(
    start: i64,
    end: i64,
    zone: &str,
    cancellation: &Cancellation,
) -> Result<Vec<Event>, ()> {
    unsafe {
        let registry = e_source_registry_new_sync(cancellation.0, null_mut());
        if registry.is_null() {
            return Err(());
        }
        let list = e_source_registry_list_enabled(registry, cs(CALENDAR_EXTENSION).as_ptr());
        let tz = i_cal_timezone_get_builtin_timezone(cs(zone).as_ptr());
        let mut items: Vec<Event> = Vec::new();
        let mut connected = false;
        let mut node = list;
        while !node.is_null() {
            let source = (*node).data;
            let client = if g_cancellable_is_cancelled(cancellation.0) == 0 {
                e_cal_client_connect_sync(
                    source,
                    EVENTS,
                    CONNECT_SECONDS,
                    cancellation.0,
                    null_mut(),
                )
            } else {
                null_mut()
            };
            if !client.is_null() {
                connected = true;
                if !tz.is_null() {
                    e_cal_client_set_default_timezone(client, tz);
                }
                e_cal_client_generate_instances_sync(
                    client,
                    start,
                    end,
                    cancellation.0,
                    collect,
                    (&mut items as *mut Vec<Event>).cast(),
                );
                g_object_unref(client);
            }
            g_object_unref(source);
            node = (*node).next;
        }
        let available = list.is_null() || connected;
        g_list_free(list);
        g_object_unref(registry);
        items.sort_by_key(|e| (!e.all_day, e.start));
        if available {
            Ok(items)
        } else {
            Err(())
        }
    }
}
