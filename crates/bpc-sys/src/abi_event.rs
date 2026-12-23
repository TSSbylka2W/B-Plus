use crate::abi_common::{bytes, c_strlen};
use crate::platform;

const MAX_LINE: usize = 1024;

fn read_line(buffer: &mut [u8]) -> Option<usize> {
    let mut len = 0_usize;
    loop {
        let byte = platform::read_byte();
        if byte < 0 {
            return (len > 0).then_some(len);
        }
        if byte == 10 {
            return Some(len);
        }
        if byte == 13 {
            continue;
        }
        if len < buffer.len() {
            buffer[len] = u8::try_from(byte).unwrap_or(0);
            len += 1;
        }
    }
}

fn trim(line: &[u8]) -> &[u8] {
    let mut start = 0_usize;
    let mut end = line.len();
    while start < end && line[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && line[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    &line[start..end]
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_read_event(events: *const *const u8, count: i64) -> i64 {
    let Ok(count) = usize::try_from(count) else {
        return 0;
    };
    if count == 0 || events.is_null() {
        return 0;
    }
    let names = unsafe { core::slice::from_raw_parts(events, count) };
    let mut buffer = [0_u8; MAX_LINE];
    loop {
        let Some(len) = read_line(&mut buffer) else {
            return 0;
        };
        let line = trim(&buffer[..len]);
        if line.is_empty() {
            continue;
        }
        for (index, name) in names.iter().enumerate() {
            if name.is_null() {
                continue;
            }
            let Some(text) = bytes(*name, c_strlen(*name)) else {
                continue;
            };
            if text == line {
                return i64::try_from(index.saturating_add(1)).unwrap_or(0);
            }
        }
    }
}
