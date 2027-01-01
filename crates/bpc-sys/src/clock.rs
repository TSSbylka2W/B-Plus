#[cfg(windows)]
mod platform {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    unsafe extern "system" {
        fn GetLocalTime(out: *mut SystemTime);
    }

    pub fn local_hour() -> u8 {
        let mut time = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        unsafe {
            GetLocalTime(core::ptr::addr_of_mut!(time));
        }
        u8::try_from(time.hour.min(23)).unwrap_or(0)
    }
}

#[cfg(not(windows))]
mod platform {
    use std::time::{SystemTime, UNIX_EPOCH};

    pub fn local_hour() -> u8 {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let hour = seconds.rem_euclid(86_400) / 3_600;
        u8::try_from(hour).unwrap_or(0)
    }
}

pub fn local_hour() -> u8 {
    platform::local_hour()
}
