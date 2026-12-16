use crate::error::SysError;
use crate::{EventLoop, TcpListener, TcpStream, UdpSocket};

fn expect<T>(result: Result<T, SysError>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("syscall failed: {error}"),
    }
}

#[test]
fn tcp_loopback_echo_round_trips() {
    let listener = expect(TcpListener::bind(0));
    let port = expect(listener.local_port());
    assert_ne!(port, 0);
    let client = expect(TcpStream::connect(port));
    let server = expect(listener.accept());
    assert_eq!(expect(client.send(b"hello")), 5);
    let mut incoming = [0_u8; 5];
    assert_eq!(expect(server.recv(&mut incoming)), 5);
    assert_eq!(&incoming, b"hello");
    assert_eq!(expect(server.send(&incoming)), 5);
    let mut reply = [0_u8; 5];
    assert_eq!(expect(client.recv(&mut reply)), 5);
    assert_eq!(&reply, b"hello");
    expect(client.set_nonblocking(true));
    expect(server.set_nonblocking(false));
    assert!(client.local_port().is_ok());
}

#[test]
fn udp_loopback_datagrams_round_trip() {
    let sender = expect(UdpSocket::bind(0));
    let receiver = expect(UdpSocket::bind(0));
    let port = expect(receiver.local_port());
    assert_ne!(port, 0);
    assert_eq!(expect(sender.send_to(b"ping", port)), 4);
    let mut buffer = [0_u8; 4];
    assert_eq!(expect(receiver.recv_from(&mut buffer)), 4);
    assert_eq!(&buffer, b"ping");
    expect(sender.set_nonblocking(true));
}

#[test]
fn duplicate_listener_bind_reports_error() {
    let listener = expect(TcpListener::bind(0));
    let port = expect(listener.local_port());
    let error = TcpListener::bind(port);
    assert!(error.is_err());
    assert_eq!(expect(listener.local_port()), port);
}

#[cfg(windows)]
#[test]
fn completion_port_round_trips_tokens() {
    let event_loop = expect(EventLoop::new());
    expect(event_loop.post(7));
    assert_eq!(expect(event_loop.wait(1000)), Some(7));
    assert_eq!(expect(event_loop.wait(0)), None);
}
