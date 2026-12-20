use crate::error::SysError;

pub fn fill_random(out: &mut [u8]) -> Result<(), SysError> {
    if out.is_empty() {
        return Ok(());
    }
    platform_fill(out)
}

#[cfg(target_os = "linux")]
fn platform_fill(out: &mut [u8]) -> Result<(), SysError> {
    unsafe extern "C" {
        fn getrandom(buf: *mut u8, buflen: usize, flags: u32) -> isize;
    }
    let mut filled = 0_usize;
    while filled < out.len() {
        let rest = &mut out[filled..];
        let written = unsafe { getrandom(rest.as_mut_ptr(), rest.len(), 0) };
        if written > 0 {
            filled += usize::try_from(written).unwrap_or(rest.len());
            continue;
        }
        let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(-1);
        if code == -4 {
            continue;
        }
        return Err(SysError::new("getrandom", code));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn platform_fill(out: &mut [u8]) -> Result<(), SysError> {
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(
            algorithm: *mut core::ffi::c_void,
            buffer: *mut u8,
            length: u32,
            flags: u32,
        ) -> i32;
    }
    let mut filled = 0_usize;
    while filled < out.len() {
        let rest = &mut out[filled..];
        let length = u32::try_from(rest.len()).unwrap_or(u32::MAX);
        let chunk = usize::try_from(length)
            .unwrap_or(rest.len())
            .min(rest.len());
        let status =
            unsafe { BCryptGenRandom(core::ptr::null_mut(), rest.as_mut_ptr(), length, 2) };
        if status != 0 {
            return Err(SysError::new("BCryptGenRandom", status));
        }
        filled += chunk;
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn platform_fill(_out: &mut [u8]) -> Result<(), SysError> {
    Err(SysError::new("csprng", 38))
}
