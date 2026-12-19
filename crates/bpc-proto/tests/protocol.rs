use bpc_proto::ProtoError;
use bpc_proto::checksum::{
    ChecksumKind, Crc32c, Fnv1a32, Fnv1a64, crc32c, fnv1a32, fnv1a64, internet_checksum,
};
use bpc_proto::http::{HttpVersion, Request, RequestBuilder, Response, ResponseBuilder};
use bpc_proto::websocket::{Frame, FrameBuilder, Opcode};

fn ok<T>(result: Result<T, ProtoError>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("protocol error: {error}"),
    }
}

#[test]
fn checksums_match_known_vectors_and_incremental_updates() {
    assert_eq!(crc32c(b""), 0);
    assert_eq!(crc32c(b"123456789"), 0xE306_9283);
    assert_eq!(crc32c(b"hello"), 0x9A71_BB4C);
    assert_eq!(fnv1a32(b"123456789"), 0xBB86_B11C);
    assert_eq!(fnv1a64(b"123456789"), 0x06D5_5739_23C6_CDFC);
    assert_eq!(fnv1a64(b"hello"), 0xA430_D846_80AA_BD0B);
    let mut crc = Crc32c::new();
    crc.update(b"1234");
    crc.update(b"56789");
    assert_eq!(crc.finish(), 0xE306_9283);
    let mut fnv32 = Fnv1a32::new();
    fnv32.update(b"1234");
    fnv32.update(b"56789");
    assert_eq!(fnv32.finish(), fnv1a32(b"123456789"));
    let mut fnv64 = Fnv1a64::new();
    fnv64.update(b"1234");
    fnv64.update(b"56789");
    assert_eq!(fnv64.finish(), fnv1a64(b"123456789"));
}

#[test]
fn internet_checksum_matches_rfc1071_and_validates_packets() {
    let sample = [0x00, 0x01, 0xF2, 0x03, 0xF4, 0xF5, 0xF6, 0xF7];
    assert_eq!(internet_checksum(&sample), 0x220D);
    let mut packet = [
        0x45, 0x00, 0x00, 0x73, 0x00, 0x00, 0x40, 0x00, 0x40, 0x11, 0x00, 0x00,
    ];
    let checksum = internet_checksum(&packet);
    let bytes = checksum.to_be_bytes();
    packet[10] = bytes[0];
    packet[11] = bytes[1];
    assert_eq!(internet_checksum(&packet), 0);
}

#[test]
fn checksum_kinds_compute_and_match() {
    let data = b"hello";
    assert!(ChecksumKind::Crc32c.matches(data, 0x9A71_BB4C));
    assert!(ChecksumKind::Fnv1a32.matches(data, 0x4F9F_2CAB));
    assert!(ChecksumKind::Fnv1a64.matches(data, 0xA430_D846_80AA_BD0B));
    assert!(ChecksumKind::Internet.matches(data, u64::from(internet_checksum(data))));
    assert_eq!(ChecksumKind::Crc32c.label(), "crc32c");
    assert_eq!(ChecksumKind::Fnv1a64.hex_digits(), 16);
    assert_eq!(ChecksumKind::Internet.hex_digits(), 4);
}

#[test]
fn http_request_round_trips_without_copying_fields() {
    let mut buffer = [0_u8; 512];
    let encoded = ok(RequestBuilder::new("POST", "/items?x=1")
        .header("Host", "example.com")
        .header("X-Trace", "abc")
        .body(b"hello")
        .checksum(ChecksumKind::Crc32c)
        .write_to(&mut buffer));
    let text = std::str::from_utf8(encoded).expect("utf8 request");
    assert!(text.contains("Content-Length: 5\r\n"));
    assert!(text.contains("X-Checksum: crc32c=9a71bb4c\r\n"));
    let request = ok(Request::parse(encoded));
    assert_eq!(request.method, "POST");
    assert_eq!(request.target, "/items?x=1");
    assert_eq!(request.version, HttpVersion::Http11);
    assert_eq!(request.headers.get("host"), Some("example.com"));
    assert_eq!(request.headers.get("X-Trace"), Some("abc"));
    assert_eq!(request.headers.get("X-Checksum"), Some("crc32c=9a71bb4c"));
    assert_eq!(request.body, b"hello");
    let base = encoded.as_ptr().addr();
    let end = base + encoded.len();
    let method_addr = request.method.as_ptr().addr();
    assert!(method_addr >= base && method_addr < end);
    let body_addr = request.body.as_ptr().addr();
    assert!(body_addr >= base && body_addr < end);
}

#[test]
fn http_response_round_trips_and_validates_framing() {
    let mut buffer = [0_u8; 512];
    let encoded = ok(ResponseBuilder::new(200, "OK")
        .header("Content-Type", "text/plain")
        .body(b"pong")
        .checksum(ChecksumKind::Fnv1a32)
        .write_to(&mut buffer));
    let response = ok(Response::parse(encoded));
    assert_eq!(response.version, HttpVersion::Http11);
    assert_eq!(response.status, 200);
    assert_eq!(response.reason, "OK");
    assert_eq!(response.headers.get("content-type"), Some("text/plain"));
    assert_eq!(response.body, b"pong");
    assert_eq!(response.headers.get("X-Checksum"), Some("fnv1a32=7adb16b7"));
    assert!(matches!(
        Response::parse(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\npong"),
        Err(ProtoError::Incomplete)
    ));
    assert!(matches!(
        Response::parse(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 1\r\n\r\nx"),
        Err(ProtoError::Invalid(_))
    ));
    assert!(matches!(
        Response::parse(b"HTTP/2.0 200 OK\r\n\r\n"),
        Err(ProtoError::Unsupported(_))
    ));
    assert!(matches!(
        Request::parse(b"GET / HTTP/1.1\r\nBad Header: x\r\n\r\n"),
        Err(ProtoError::Invalid(_))
    ));
}

#[test]
fn http_builders_reject_invalid_inputs_and_small_buffers() {
    let mut scratch = [0_u8; 128];
    assert!(matches!(
        RequestBuilder::new("BAD METHOD", "/").write_to(&mut scratch),
        Err(ProtoError::Invalid(_))
    ));
    assert!(matches!(
        ResponseBuilder::new(99, "Bad").write_to(&mut scratch),
        Err(ProtoError::Invalid(_))
    ));
    assert!(matches!(
        RequestBuilder::new("GET", "/")
            .header("Content-Length", "3")
            .write_to(&mut scratch),
        Err(ProtoError::Invalid(_))
    ));
    assert!(matches!(
        RequestBuilder::new("GET", "/")
            .header("X", "line\r\nbreak")
            .write_to(&mut scratch),
        Err(ProtoError::Invalid(_))
    ));
    let builder = RequestBuilder::new("GET", "/");
    let mut tiny = [0_u8; 4];
    assert_eq!(builder.write_to(&mut tiny), Err(ProtoError::BufferTooSmall));
    let request = RequestBuilder::new("GET", "/").version(HttpVersion::Http10);
    let mut out = [0_u8; 128];
    let encoded = ok(request.write_to(&mut out));
    assert!(encoded.starts_with(b"GET / HTTP/1.0\r\n"));
}

#[test]
fn websocket_frames_round_trip_masked_and_unmasked() {
    let mut buffer = [0_u8; 64];
    let encoded = ok(FrameBuilder::new(Opcode::Text, b"hello")
        .mask([0x37, 0xFA, 0x21, 0x3D])
        .write_to(&mut buffer));
    assert_eq!(
        encoded,
        &[
            0x81, 0x85, 0x37, 0xFA, 0x21, 0x3D, 0x5F, 0x9F, 0x4D, 0x51, 0x58
        ]
    );
    let raw = ok(Frame::parse(encoded));
    assert!(raw.fin);
    assert!(raw.masked);
    assert_eq!(raw.opcode, Opcode::Text);
    assert_eq!(raw.payload, &[0x5F, 0x9F, 0x4D, 0x51, 0x58]);
    let mut owned = [0_u8; 64];
    owned[..encoded.len()].copy_from_slice(encoded);
    let decoded = ok(Frame::parse_mut(&mut owned[..encoded.len()]));
    assert!(!decoded.masked);
    assert_eq!(decoded.payload, b"hello");
    let mut plain = [0_u8; 32];
    let encoded = ok(FrameBuilder::new(Opcode::Pong, b"ok").write_to(&mut plain));
    let frame = ok(Frame::parse(encoded));
    assert_eq!(frame.opcode, Opcode::Pong);
    assert_eq!(frame.payload, b"ok");
}

#[test]
fn websocket_extended_lengths_and_invalid_frames() {
    for length in [126_usize, 65_536_usize] {
        let payload = vec![b'x'; length];
        let mut buffer = vec![0_u8; length + 16];
        let encoded_len =
            ok(FrameBuilder::new(Opcode::Binary, &payload).write_to(&mut buffer)).len();
        let frame = ok(Frame::parse(&buffer[..encoded_len]));
        assert_eq!(frame.payload.len(), length);
        assert_eq!(frame.payload, payload.as_slice());
        assert_eq!(frame.opcode, Opcode::Binary);
    }
    assert!(matches!(Frame::parse(&[0x81]), Err(ProtoError::Incomplete)));
    assert!(matches!(
        Frame::parse(&[0xC1, 0x00]),
        Err(ProtoError::Invalid(_))
    ));
    assert!(matches!(
        FrameBuilder::new(Opcode::Ping, b"").fin(false),
        Err(ProtoError::Invalid(_))
    ));
    let mut out = [0_u8; 256];
    let oversized = [b'x'; 126];
    assert!(matches!(
        FrameBuilder::new(Opcode::Ping, &oversized).write_to(&mut out),
        Err(ProtoError::Invalid(_))
    ));
}
