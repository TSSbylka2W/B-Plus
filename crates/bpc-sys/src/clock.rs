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

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn read_tsc_hw() -> u64 {
    let low: u32;
    let high: u32;
    unsafe {
        core::arch::asm!(
            "lfence",
            "rdtscp",
            "lfence",
            out("eax") low,
            out("edx") high,
            out("ecx") _
        );
    }
    (u64::from(high) << 32) | u64::from(low)
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
fn read_tsc_hw() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    u64::try_from(nanos).unwrap_or(u64::MAX)
}

pub fn read_tsc_fenced() -> u64 {
    read_tsc_hw()
}
