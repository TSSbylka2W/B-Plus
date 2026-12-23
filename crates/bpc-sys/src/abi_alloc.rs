use crate::platform;

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_alloc(size: i64) -> *mut u8 {
    usize::try_from(size)
        .ok()
        .filter(|value| *value > 0)
        .map_or(core::ptr::null_mut(), |value| platform::alloc(value, false))
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_alloc_zeroed(size: i64) -> *mut u8 {
    usize::try_from(size)
        .ok()
        .filter(|value| *value > 0)
        .map_or(core::ptr::null_mut(), |value| platform::alloc(value, true))
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_free(pointer: *mut u8) {
    platform::free(pointer);
}
