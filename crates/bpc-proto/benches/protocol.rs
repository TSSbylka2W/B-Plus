use bpc_proto::checksum::{crc32c, fnv1a32, fnv1a64, internet_checksum};
use bpc_proto::http::{Request, Response};
use bpc_proto::http::{RequestBuilder, ResponseBuilder};
use bpc_proto::packet::{Ipv4Header, udp_checksum};
use bpc_proto::websocket::{Frame, FrameBuilder, Opcode};
use std::hint::black_box;
use std::time::Instant;

fn measure<F: FnMut()>(name: &str, iterations: u32, mut run: F) {
    let start = Instant::now();
    for _ in 0..iterations {
        run();
    }
    let elapsed = start.elapsed();
    let seconds = elapsed.as_secs_f64();
    let rate = f64::from(iterations) / seconds.max(f64::EPSILON);
    println!("{name:>24}: {elapsed:?} total, {rate:.0} ops/s");
}

fn main() {
    let data = vec![0xA5_u8; 16 * 1024];
    let bytes = data.as_slice();
    measure("crc32c 16KiB", 20_000, || {
        black_box(crc32c(black_box(bytes)));
    });
    measure("fnv1a32 16KiB", 20_000, || {
        black_box(fnv1a32(black_box(bytes)));
    });
    measure("fnv1a64 16KiB", 20_000, || {
        black_box(fnv1a64(black_box(bytes)));
    });
    measure("internet 16KiB", 20_000, || {
        black_box(internet_checksum(black_box(bytes)));
    });
    let mut request_buffer = [0_u8; 512];
    let Ok(encoded) = RequestBuilder::new("GET", "/items?x=1")
        .header("Host", "example.com")
        .body(b"hello")
        .checksum(bpc_proto::checksum::ChecksumKind::Crc32c)
        .write_to(&mut request_buffer)
    else {
        return;
    };
    let request = encoded;
    measure("http request parse", 200_000, || {
        if let Ok(parsed) = Request::parse(black_box(request)) {
            black_box(parsed.body.len());
        }
    });
    let mut response_buffer = [0_u8; 512];
    let Ok(encoded) = ResponseBuilder::new(200, "OK")
        .header("Content-Type", "text/plain")
        .body(b"pong")
        .write_to(&mut response_buffer)
    else {
        return;
    };
    let response = encoded;
    measure("http response parse", 200_000, || {
        if let Ok(parsed) = Response::parse(black_box(response)) {
            black_box(parsed.headers.count_name("Content-Length"));
        }
    });
    let mut frame_buffer = [0_u8; 256];
    let Ok(encoded) = FrameBuilder::new(Opcode::Text, b"hello")
        .mask([0x37, 0xFA, 0x21, 0x3D])
        .write_to(&mut frame_buffer)
    else {
        return;
    };
    let frame = encoded;
    measure("websocket parse", 200_000, || {
        if let Ok(parsed) = Frame::parse(black_box(frame)) {
            black_box(parsed.payload.len());
        }
    });
    let mut udp = [0_u8; 64];
    udp[0..2].copy_from_slice(&[0x12, 0x34]);
    udp[2..4].copy_from_slice(&[0x56, 0x78]);
    udp[4..6].copy_from_slice(&[0x00, 0x20]);
    measure("udp checksum", 200_000, || {
        if let Ok(value) = udp_checksum([192, 168, 0, 1], [192, 168, 0, 199], black_box(&udp)) {
            black_box(value);
        }
    });
    let mut ipv4 = [0_u8; 20];
    ipv4[0] = 0x45;
    ipv4[2..4].copy_from_slice(&[0x00, 0x14]);
    ipv4[8] = 64;
    ipv4[9] = 17;
    measure("ipv4 parse", 200_000, || {
        if let Ok(parsed) = Ipv4Header::parse(black_box(&ipv4)) {
            black_box(parsed.total_len);
        }
    });
    println!("status=ok");
}
