#![no_main]

use bpc_proto::packet::{Ipv4Header, TcpHeader, UdpHeader};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = Ipv4Header::parse(data);
    let _ = UdpHeader::parse(data);
    let _ = TcpHeader::parse(data);
});
