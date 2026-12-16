#![no_main]

use bpc_proto::http::Response;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = Response::parse(data);
});
