#![no_main]

use bpc_proto::websocket::Frame;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = Frame::parse(data);
    let mut owned = data.to_vec();
    let _ = Frame::parse_mut(&mut owned);
});
