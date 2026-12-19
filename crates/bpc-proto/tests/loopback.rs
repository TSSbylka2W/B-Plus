use bpc_proto::checksum::ChecksumKind;
use bpc_proto::http::{Request, RequestBuilder, Response, ResponseBuilder};
use bpc_proto::websocket::{Frame, FrameBuilder, Opcode};
use bpc_sys::{TcpListener, TcpStream};
use std::thread;

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("loopback failure: {error}"),
    }
}

fn join(handle: thread::JoinHandle<()>) {
    assert!(handle.join().is_ok(), "loopback server thread panicked");
}

#[test]
fn http_round_trip_over_loopback_tcp() {
    let listener = ok(TcpListener::bind(0));
    let port = ok(listener.local_port());
    let server = thread::spawn(move || {
        let stream = ok(listener.accept());
        let mut buffer = [0_u8; 1024];
        let count = ok(stream.recv(&mut buffer));
        let request = ok(Request::parse(&buffer[..count]));
        assert_eq!(request.method, "POST");
        assert_eq!(request.target, "/echo");
        assert_eq!(request.headers.get("Host"), Some("127.0.0.1"));
        assert_eq!(request.headers.get("X-Checksum"), Some("crc32c=9a71bb4c"));
        assert_eq!(request.body, b"hello");
        let mut output = [0_u8; 1024];
        let response = ok(ResponseBuilder::new(200, "OK")
            .header("Content-Type", "application/octet-stream")
            .body(request.body)
            .checksum(ChecksumKind::Fnv1a32)
            .write_to(&mut output));
        ok(stream.send(response));
    });
    let client = ok(TcpStream::connect(port));
    let mut request_buffer = [0_u8; 1024];
    let request = ok(RequestBuilder::new("POST", "/echo")
        .header("Host", "127.0.0.1")
        .body(b"hello")
        .checksum(ChecksumKind::Crc32c)
        .write_to(&mut request_buffer));
    assert_eq!(ok(client.send(request)), request.len());
    let mut response_buffer = [0_u8; 1024];
    let count = ok(client.recv(&mut response_buffer));
    let response = ok(Response::parse(&response_buffer[..count]));
    assert_eq!(response.status, 200);
    assert_eq!(response.reason, "OK");
    assert_eq!(response.headers.get("Content-Length"), Some("5"));
    assert_eq!(
        response.headers.get("Content-Type"),
        Some("application/octet-stream")
    );
    assert_eq!(response.headers.get("X-Checksum"), Some("fnv1a32=4f9f2cab"));
    assert_eq!(response.body, b"hello");
    join(server);
}

#[test]
fn websocket_frame_round_trip_over_loopback_tcp() {
    let listener = ok(TcpListener::bind(0));
    let port = ok(listener.local_port());
    let server = thread::spawn(move || {
        let stream = ok(listener.accept());
        let mut buffer = [0_u8; 128];
        let count = ok(stream.recv(&mut buffer));
        let frame = ok(Frame::parse_mut(&mut buffer[..count]));
        assert_eq!(frame.opcode, Opcode::Text);
        assert!(frame.fin);
        assert_eq!(frame.payload, b"hello");
        let mut output = [0_u8; 128];
        let response = ok(FrameBuilder::new(Opcode::Text, frame.payload).write_to(&mut output));
        ok(stream.send(response));
    });
    let client = ok(TcpStream::connect(port));
    let mut buffer = [0_u8; 128];
    let frame = ok(FrameBuilder::new(Opcode::Text, b"hello")
        .mask([0x37, 0xFA, 0x21, 0x3D])
        .write_to(&mut buffer));
    assert_eq!(ok(client.send(frame)), frame.len());
    let mut response = [0_u8; 128];
    let count = ok(client.recv(&mut response));
    let decoded = ok(Frame::parse(&response[..count]));
    assert_eq!(decoded.opcode, Opcode::Text);
    assert!(!decoded.masked);
    assert_eq!(decoded.payload, b"hello");
    join(server);
}
