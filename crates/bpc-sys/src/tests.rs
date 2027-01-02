#[cfg(windows)]
use crate::EventLoop;
use crate::error::SysError;
use crate::{RawSocket, TcpListener, TcpStream, UdpSocket};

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

#[test]
fn accept_timeout_expires_within_bound() {
    let listener = expect(TcpListener::bind(0));
    expect(listener.set_timeout(80));
    let started = std::time::Instant::now();
    let result = listener.accept_timeout(80);
    let elapsed = started.elapsed();
    assert!(result.is_err());
    assert!(elapsed >= std::time::Duration::from_millis(50));
    assert!(elapsed < std::time::Duration::from_secs(2));
}

#[test]
fn connect_timeout_reaches_loopback_listener() {
    let listener = expect(TcpListener::bind(0));
    let port = expect(listener.local_port());
    let client = expect(TcpStream::connect_timeout(port, 1000));
    let server = expect(listener.accept_timeout(1000));
    assert_eq!(expect(client.send(b"ok")), 2);
    let mut incoming = [0_u8; 2];
    assert_eq!(expect(server.recv(&mut incoming)), 2);
    assert_eq!(&incoming, b"ok");
}

#[test]
fn set_timeout_rejects_out_of_range_values() {
    let listener = expect(TcpListener::bind(0));
    assert!(listener.set_timeout(0).is_err());
    assert!(listener.set_timeout(600_001).is_err());
    expect(listener.set_timeout(1));
    expect(listener.set_timeout(600_000));
}

#[test]
fn connect_timeout_fails_closed_port() {
    let listener = expect(TcpListener::bind(0));
    let port = expect(listener.local_port());
    drop(listener);
    let result = TcpStream::connect_timeout(port, 200);
    assert!(result.is_err());
}

#[cfg(windows)]
#[test]
fn completion_port_round_trips_tokens() {
    let event_loop = expect(EventLoop::new());
    expect(event_loop.post(7));
    assert_eq!(expect(event_loop.wait(1000)), Some(7));
    assert_eq!(expect(event_loop.wait(0)), None);
}

#[test]
fn simd_internet_checksum_matches_scalar_across_lengths() {
    let mut data = vec![0_u8; 4096];
    let mut state = 0x1234_5678_u32;
    for byte in &mut data {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *byte = u8::try_from(state >> 24).unwrap_or(0);
    }
    for length in 0..=data.len() {
        let slice = &data[..length];
        assert_eq!(
            crate::simd::internet_checksum(slice),
            crate::simd::internet_checksum_scalar(slice),
            "checksum length {length}"
        );
        assert_eq!(
            crate::simd::internet_sum(slice),
            crate::simd::internet_sum_scalar(slice),
            "sum length {length}"
        );
    }
    assert_eq!(
        crate::simd::internet_checksum(b"\x00\x01\xF2\x03\xF4\xF5\xF6\xF7"),
        0x220D
    );
}

#[test]
fn crc32c_hardware_matches_scalar_across_lengths() {
    assert_eq!(crate::simd::crc32c(b"123456789"), 0xE306_9283);
    assert_eq!(crate::simd::crc32c(b""), 0);
    let mut data = [0_u8; 1023];
    for (index, byte) in data.iter_mut().enumerate() {
        *byte = u8::try_from(index % 251).unwrap_or(0);
    }
    for length in 0..=data.len() {
        let slice = &data[..length];
        assert_eq!(
            crate::simd::crc32c(slice),
            crate::simd::crc32c_scalar(slice),
            "crc length {length}"
        );
    }
    let features = crate::simd::cpu_features();
    #[cfg(target_arch = "x86_64")]
    assert!(features.sse2);
    #[cfg(not(target_arch = "x86_64"))]
    assert!(!features.sse2);
}

#[test]
fn raw_socket_creation_handles_missing_privileges() {
    let Ok(socket) = RawSocket::new(1) else {
        return;
    };
    assert_ne!(socket.raw(), 0);
    expect(socket.set_nonblocking(true));
    expect(socket.set_nonblocking(false));
}

#[test]
fn preferred_backend_matches_platform() {
    let backend = crate::preferred_backend();
    #[cfg(windows)]
    assert_eq!(backend, crate::EventBackend::Iocp);
    #[cfg(target_os = "linux")]
    assert_eq!(
        backend,
        if crate::io_uring_supported() {
            crate::EventBackend::IoUring
        } else {
            crate::EventBackend::Epoll
        }
    );
    #[cfg(not(any(windows, target_os = "linux")))]
    assert_eq!(backend, crate::EventBackend::Epoll);
}
