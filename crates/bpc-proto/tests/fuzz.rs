use bpc_proto::checksum::{internet_checksum, internet_checksum_scalar};
use bpc_proto::http::{Request, Response};
use bpc_proto::packet::{Ipv4Header, TcpHeader, UdpHeader};
use bpc_proto::websocket::Frame;

fn next_state(state: &mut u32) -> u32 {
    let mut value = *state;
    value ^= value << 13;
    value ^= value >> 17;
    value ^= value << 5;
    *state = value;
    value
}

fn mutate(base: &[u8], rng: &mut u32, corpus: &mut Vec<u8>) {
    corpus.clear();
    corpus.extend_from_slice(base);
    let choice = next_state(rng) % 6;
    match choice {
        0 => {
            let length = usize::try_from(next_state(rng) % 96).unwrap_or(0);
            for _ in 0..length {
                let byte = u8::try_from(next_state(rng) & 0xFF).unwrap_or(0);
                corpus.push(byte);
            }
        }
        1 => {
            if !corpus.is_empty() {
                let bound = u32::try_from(corpus.len())
                    .unwrap_or(u32::MAX)
                    .saturating_add(1);
                let length = usize::try_from(next_state(rng) % bound).unwrap_or(0);
                corpus.truncate(length);
            }
        }
        2 => {
            through_flip(corpus, rng);
        }
        3 => {
            through_flip(corpus, rng);
            through_flip(corpus, rng);
        }
        4 => {
            let seed = next_state(rng);
            corpus.clear();
            let length = usize::try_from(seed % 160).unwrap_or(0);
            for _ in 0..length {
                let byte = u8::try_from(next_state(rng) & 0xFF).unwrap_or(0);
                corpus.push(byte);
            }
        }
        _ => {
            for byte in corpus.iter_mut() {
                if next_state(rng) & 1 == 0 {
                    *byte ^= 0x80;
                }
            }
        }
    }
}

fn through_flip(corpus: &mut [u8], rng: &mut u32) {
    if corpus.is_empty() {
        return;
    }
    let bound = u32::try_from(corpus.len()).unwrap_or(u32::MAX);
    let index = usize::try_from(next_state(rng) % bound).unwrap_or(0);
    if let Some(byte) = corpus.get_mut(index) {
        *byte ^= u8::try_from((next_state(rng) & 0xFF) | 1).unwrap_or(1);
    }
}

fn check_parsers(data: &[u8]) {
    let _ = Request::parse(data);
    let _ = Response::parse(data);
    let _ = Frame::parse(data);
    let _ = Ipv4Header::parse(data);
    let _ = UdpHeader::parse(data);
    let _ = TcpHeader::parse(data);
    if let Ok(request) = Request::parse(data) {
        for header in request.headers.iter() {
            assert_ne!(header.name, "");
        }
        assert!(request.body.len() <= data.len());
    }
    if let Ok(frame) = Frame::parse(data) {
        assert!(frame.payload.len() <= data.len());
    }
}

#[test]
fn mutated_protocol_inputs_never_panic() {
    let request =
        b"POST /items?x=1 HTTP/1.1\r\nHost: example.com\r\nContent-Length: 5\r\n\r\nhello";
    let response = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 4\r\n\r\npong";
    let frame = [
        0x81_u8, 0x85, 0x37, 0xFA, 0x21, 0x3D, 0x5F, 0x9F, 0x4D, 0x51, 0x58,
    ];
    let ipv4 = [
        0x45, 0x00, 0x00, 0x73, 0x00, 0x00, 0x40, 0x00, 0x40, 0x11, 0xB8, 0x61, 192, 168, 0, 1,
        192, 168, 0, 199,
    ];
    let udp = [
        0x12, 0x34, 0x56, 0x78, 0x00, 0x0D, 0xD1, 0x3C, b'h', b'e', b'l', b'l', b'o',
    ];
    let tcp = [
        0x04, 0xD2, 0x00, 0x50, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x50, 0x02, 0xFF,
        0xFF, 0xD2, 0x57, 0x00, 0x00, b'a', b'b', b'c',
    ];
    let seeds: [&[u8]; 6] = [request, response, &frame, &ipv4, &udp, &tcp];
    let mut rng = 0xA5A5_1234_u32;
    let mut corpus = Vec::new();
    for seed in seeds {
        for _ in 0..400 {
            mutate(seed, &mut rng, &mut corpus);
            check_parsers(&corpus);
        }
    }
    for length in 0..=512_usize {
        let mut data = vec![0_u8; length];
        for (index, byte) in data.iter_mut().enumerate() {
            let value = u8::try_from((index * 37 + length) & 0xFF).unwrap_or(0);
            *byte = value;
        }
        assert_eq!(internet_checksum(&data), internet_checksum_scalar(&data));
        check_parsers(&data);
    }
}
