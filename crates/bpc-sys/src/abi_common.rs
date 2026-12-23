pub fn bytes<'a>(pointer: *const u8, len: usize) -> Option<&'a [u8]> {
    if len == 0 {
        return Some(&[]);
    }
    if pointer.is_null() {
        return None;
    }
    Some(unsafe { core::slice::from_raw_parts(pointer, len) })
}

pub fn bytes_mut<'a>(pointer: *mut u8, len: usize) -> Option<&'a mut [u8]> {
    if len == 0 {
        return Some(&mut []);
    }
    if pointer.is_null() {
        return None;
    }
    Some(unsafe { core::slice::from_raw_parts_mut(pointer, len) })
}

pub fn c_strlen(pointer: *const u8) -> usize {
    if pointer.is_null() {
        return 0;
    }
    let mut len = 0_usize;
    loop {
        let byte = unsafe { pointer.add(len).read() };
        if byte == 0 {
            return len;
        }
        len += 1;
    }
}
