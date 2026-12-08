use super::{focus, Int, Obj, UInt, TRUE};
use std::{
    fs::File,
    io::Read,
    os::fd::{AsRawFd, FromRawFd},
    ptr::null_mut,
};

const IO_READABLE: Int = 1;
#[link(name = "glib-2.0")]
extern "C" {
    fn g_unix_fd_add(
        fd: Int,
        condition: Int,
        callback: unsafe extern "C" fn(Int, Int, Obj) -> Int,
        data: Obj,
    ) -> UInt;
}
pub struct Alarm(File);
impl Alarm {
    pub unsafe fn new() -> Option<Self> {
        Self::listen(dispatch)
    }
    pub(crate) unsafe fn listen(
        callback: unsafe extern "C" fn(Int, Int, Obj) -> Int,
    ) -> Option<Self> {
        let fd = libc::timerfd_create(libc::CLOCK_REALTIME, libc::TFD_CLOEXEC | libc::TFD_NONBLOCK);
        if fd < 0 {
            return None;
        }
        let file = File::from_raw_fd(fd);
        if g_unix_fd_add(fd, IO_READABLE, callback, null_mut()) == 0 {
            return None;
        }
        Some(Self(file))
    }
    pub unsafe fn schedule(&self, epoch: Option<u64>) -> bool {
        self.schedule_after_epoch(epoch.map(std::time::Duration::from_secs))
    }
    pub(crate) fn fired(&self) -> bool {
        (&self.0).read_exact(&mut 0u64.to_ne_bytes()).is_ok()
    }
    pub(crate) unsafe fn schedule_after_epoch(&self, epoch: Option<std::time::Duration>) -> bool {
        let elapsed = epoch.unwrap_or_default();
        let spec = libc::itimerspec {
            it_interval: libc::timespec {
                tv_sec: 0,
                tv_nsec: 0,
            },
            it_value: libc::timespec {
                tv_sec: elapsed.as_secs().try_into().unwrap_or(libc::time_t::MAX),
                tv_nsec: elapsed.subsec_nanos().into(),
            },
        };
        libc::timerfd_settime(
            self.0.as_raw_fd(),
            libc::TFD_TIMER_ABSTIME,
            &spec,
            null_mut(),
        ) == 0
    }
}
unsafe extern "C" fn dispatch(_: Int, _: Int, _: Obj) -> Int {
    if let Some(f) = focus() {
        if let Some(alarm) = &f.alarm {
            if alarm.fired() {
                f.refresh()
            }
        }
    }
    TRUE
}
