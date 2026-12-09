use crate::gtk::{cs, g_free, Obj, Str};
use std::ffi::CStr;
#[link(name = "glib-2.0")]
extern "C" {
    fn g_date_time_new_from_unix_local(value: i64) -> Obj;
    fn g_date_time_new_local(y: i32, m: i32, d: i32, h: i32, min: i32, sec: f64) -> Obj;
    fn g_date_time_unref(value: Obj);
    fn g_date_time_add_months(value: Obj, months: i32) -> Obj;
    fn g_date_time_get_day_of_week(value: Obj) -> i32;
    fn g_date_time_add_days(value: Obj, days: i32) -> Obj;
    fn g_date_time_get_year(value: Obj) -> i32;
    fn g_date_time_get_month(value: Obj) -> i32;
    fn g_date_time_get_day_of_month(value: Obj) -> i32;
    fn g_date_time_to_unix(value: Obj) -> i64;
    fn g_date_time_format(value: Obj, format: Str) -> *mut std::ffi::c_char;
    fn g_date_time_get_timezone(value: Obj) -> Obj;
    fn g_time_zone_get_identifier(value: Obj) -> Str;
}
pub(super) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
pub(super) struct Date(Obj);
impl Drop for Date {
    fn drop(&mut self) {
        unsafe { g_date_time_unref(self.0) }
    }
}
impl Date {
    pub fn at(ts: i64) -> Self {
        unsafe { Self(g_date_time_new_from_unix_local(ts)) }
    }
    pub fn local(y: i32, m: i32, d: i32, h: i32, min: i32, sec: i32) -> Option<Self> {
        let ptr = unsafe { g_date_time_new_local(y, m, d, h, min, sec as f64) };
        (!ptr.is_null()).then_some(ptr).map(Self)
    }
    pub fn midnight() -> Self {
        let d = Self::at(now());
        unsafe {
            Self::local(
                g_date_time_get_year(d.0),
                g_date_time_get_month(d.0),
                g_date_time_get_day_of_month(d.0),
                0,
                0,
                0,
            )
            .unwrap_or(d)
        }
    }
    pub fn offset(&self, days: i32) -> Self {
        unsafe { Self(g_date_time_add_days(self.0, days)) }
    }
    pub fn day(&self) -> i32 {
        unsafe { g_date_time_get_day_of_month(self.0) }
    }
    pub fn weekday(&self) -> i32 {
        unsafe { g_date_time_get_day_of_week(self.0) }
    }
    pub fn shift_month(&self, months: i32) -> Option<Self> {
        let p = unsafe { g_date_time_add_months(self.0, months) };
        (!p.is_null()).then_some(p).map(Self)
    }
    pub fn unix(&self) -> i64 {
        unsafe { g_date_time_to_unix(self.0) }
    }
    pub fn zone(&self) -> String {
        unsafe {
            CStr::from_ptr(g_time_zone_get_identifier(g_date_time_get_timezone(self.0)))
                .to_string_lossy()
                .into_owned()
        }
    }
    pub fn lunar_label(&self) -> String {
        unsafe {
            super::lunar::label(
                g_date_time_get_day_of_month(self.0),
                g_date_time_get_month(self.0),
                g_date_time_get_year(self.0),
            )
        }
    }
    pub fn format(&self, fmt: &str) -> String {
        if fmt == super::TIME || fmt == super::NUMBER_FORMAT {
            return self.system_format(fmt);
        }
        const DAYS: [&str; 7] = [
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
            "Sunday",
        ];
        const VN_DAYS: [&str; 7] = [
            "Thứ hai",
            "Thứ ba",
            "Thứ tư",
            "Thứ năm",
            "Thứ sáu",
            "Thứ bảy",
            "Chủ nhật",
        ];
        const VN_ABBREVIATIONS: [&str; 7] = ["T2", "T3", "T4", "T5", "T6", "T7", "CN"];
        const MONTHS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        let vi = crate::language::vietnamese();
        let weekday = (self.weekday() - 1) as usize;
        let month = unsafe { g_date_time_get_month(self.0) };
        let month_name = if vi {
            format!("tháng {month}")
        } else {
            MONTHS[(month - 1) as usize].to_owned()
        };
        let localized = fmt
            .replace("%A", if vi { VN_DAYS[weekday] } else { DAYS[weekday] })
            .replace(
                "%a",
                if vi {
                    VN_ABBREVIATIONS[weekday]
                } else {
                    &DAYS[weekday][..3]
                },
            )
            .replace("%B", &month_name);
        self.system_format(&localized)
    }
    fn system_format(&self, fmt: &str) -> String {
        unsafe {
            let p = g_date_time_format(self.0, cs(fmt).as_ptr());
            if p.is_null() {
                return String::new();
            }
            let out = CStr::from_ptr(p).to_string_lossy().into_owned();
            g_free(p.cast());
            out
        }
    }
}

#[cfg(test)]
mod month_tests {
    use super::*;
    #[test]
    fn dates_follow_the_selected_interface_language() {
        let date = Date::local(2026, 12, 9, 0, 0, 0).unwrap();
        unsafe {
            crate::language::select(1);
        }
        assert_eq!(date.format(super::super::MONTH), "tháng 12 2026");
        assert_eq!(date.format(super::super::WEEKDAY_FORMAT), "T4");
        unsafe {
            crate::language::select(2);
        }
        assert_eq!(date.format(super::super::MONTH), "December 2026");
        assert_eq!(date.format(super::super::WEEKDAY_FORMAT), "Wed");
    }
    #[test]
    fn month_navigation_clamps_at_end_and_keeps_monday_first() {
        let jan = Date::local(2024, 1, 31, 0, 0, 0).unwrap();
        let feb = jan.shift_month(1).unwrap();
        assert_eq!(feb.day(), 29);
        let first = feb.offset(1 - feb.day());
        assert_eq!(first.weekday(), 4);
        assert_eq!(first.shift_month(-1).unwrap().weekday(), 1);
    }
}
