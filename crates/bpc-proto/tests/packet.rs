use bpc_proto::ProtoError;
use bpc_proto::packet::{
    IPPROTO_TCP, IPPROTO_UDP, Ipv4Header, TcpHeader, UdpHeader, ipv4_checksum, pseudo_header_sum,
    tcp_checksum, udp_checksum,
};
use bpc_sys::simd;

fn ok<T>(result: Result<T, ProtoError>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("packet error: {error}"),
    }
}

#[test]
fn ipv4_header_parses_without_options_and_validates_checksum() {
    let mut packet = vec![0_u8; 115];
    let header = [
        0x45, 0x00, 0x00, 0x73, 0x00, 0x00, 0x40, 0x00, 0x40, 0x11, 0xB8, 0x61, 192, 168, 0, 1,
        192, 168, 0, 199,
    ];
    packet[..20].copy_from_slice(&header);
    let parsed = ok(Ipv4Header::parse(&packet));
    assert_eq!(parsed.header_len, 20);
    assert_eq!(parsed.total_len, 115);
    assert_eq!(parsed.identification, 0);
    assert_eq!(parsed.ttl, 64);
    assert_eq!(parsed.protocol, IPPROTO_UDP);
    assert_eq!(parsed.checksum, 0xB861);
    assert!(parsed.checksum_valid);
    assert!(!parsed.is_fragmented());
    assert_eq!(parsed.source, [192, 168, 0, 1]);
    assert_eq!(parsed.destination, [192, 168, 0, 199]);
    assert_eq!(parsed.options, &[] as &[u8]);
    assert_eq!(parsed.payload.len(), 95);
    packet[8] = 63;
    let corrupted = ok(Ipv4Header::parse(&packet));
    assert!(!corrupted.checksum_valid);
}

#[test]
fn ipv4_header_supports_options_and_rejects_malformed_data() {
    let mut packet = vec![0_u8; 40];
    let header = [
        0x46, 0x00, 0x00, 0x28, 0x12, 0x34, 0x40, 0x00, 0x40, 0x06, 0x11, 0x98, 10, 0, 0, 1, 10, 0,
        0, 2, 1, 1, 1, 1,
    ];
    packet[..24].copy_from_slice(&header);
    let parsed = ok(Ipv4Header::parse(&packet));
    assert_eq!(parsed.header_len, 24);
    assert_eq!(parsed.options, &[1, 1, 1, 1]);
    assert_eq!(parsed.payload.len(), 16);
    assert!(parsed.checksum_valid);
    assert_eq!(ipv4_checksum(&header[..24]), 0);
    assert!(matches!(
        Ipv4Header::parse(&[]),
        Err(ProtoError::Incomplete)
    ));
    assert!(matches!(
        Ipv4Header::parse(&[0x65; 20]),
        Err(ProtoError::Invalid(_))
    ));
    assert!(matches!(
        Ipv4Header::parse(&[0x44; 20]),
        Err(ProtoError::Invalid(_))
    ));
    assert!(matches!(
        Ipv4Header::parse(&[0x45; 10]),
        Err(ProtoError::Incomplete)
    ));
    let mut short_total = header;
    short_total[2] = 0;
    short_total[3] = 10;
    assert!(matches!(
        Ipv4Header::parse(&short_total),
        Err(ProtoError::Invalid(_))
    ));
    let mut long_total = header;
    long_total[2] = 0x01;
    long_total[3] = 0x00;
    assert!(matches!(
        Ipv4Header::parse(&long_total),
        Err(ProtoError::Incomplete)
    ));
}

#[test]
fn udp_header_and_checksum_match_reference_vector() {
    let segment = [
        0x12, 0x34, 0x56, 0x78, 0x00, 0x0D, 0x00, 0x00, b'h', b'e', b'l', b'l', b'o',
    ];
    let source = [192, 168, 0, 1];
    let destination = [192, 168, 0, 199];
    let computed = ok(udp_checksum(source, destination, &segment));
    assert_eq!(computed, 0xD13C);
    assert_eq!(
        pseudo_header_sum(source, destination, IPPROTO_UDP, segment.len()),
        simd::internet_sum(&{
            let mut pseudo = [0_u8; 12];
            pseudo[0..4].copy_from_slice(&source);
            pseudo[4..8].copy_from_slice(&destination);
            pseudo[9] = IPPROTO_UDP;
            pseudo[10..12].copy_from_slice(&[0, 13]);
            pseudo
        })
    );
    let mut filled = segment;
    filled[6..8].copy_from_slice(&computed.to_be_bytes());
    let mut pseudo = [0_u8; 12];
    pseudo[0..4].copy_from_slice(&source);
    pseudo[4..8].copy_from_slice(&destination);
    pseudo[9] = IPPROTO_UDP;
    pseudo[10..12].copy_from_slice(&u16::try_from(filled.len()).unwrap_or(0).to_be_bytes());
    let total = pseudo_header_sum(source, destination, IPPROTO_UDP, filled.len())
        .wrapping_add(simd::internet_sum(&filled));
    assert_eq!(simd::fold_checksum(total), 0);
    let header = ok(UdpHeader::parse(&filled));
    assert_eq!(header.source_port, 0x1234);
    assert_eq!(header.destination_port, 0x5678);
    assert_eq!(header.length, 13);
    assert_eq!(header.checksum, 0xD13C);
    assert_eq!(header.payload, b"hello");
    assert!(matches!(
        UdpHeader::parse(&[0; 4]),
        Err(ProtoError::Incomplete)
    ));
    assert!(matches!(
        UdpHeader::parse(&[0, 0, 0, 0, 0, 4, 0, 0]),
        Err(ProtoError::Invalid(_))
    ));
    assert!(matches!(
        UdpHeader::parse(&[0, 0, 0, 0, 0, 20, 0, 0, 0]),
        Err(ProtoError::Incomplete)
    ));
    assert!(matches!(
        udp_checksum(source, destination, &[0; 4]),
        Err(ProtoError::Incomplete)
    ));
}

#[test]
fn tcp_header_and_checksum_match_reference_vector() {
    let mut segment = [
        0x04, 0xD2, 0x00, 0x50, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x50, 0x02, 0xFF,
        0xFF, 0x00, 0x00, 0x00, 0x00, b'a', b'b', b'c',
    ];
    let source = [10, 0, 0, 1];
    let destination = [10, 0, 0, 2];
    let computed = ok(tcp_checksum(source, destination, &segment));
    assert_eq!(computed, 0xD257);
    segment[16..18].copy_from_slice(&computed.to_be_bytes());
    let total = pseudo_header_sum(source, destination, IPPROTO_TCP, segment.len())
        .wrapping_add(simd::internet_sum(&segment));
    assert_eq!(simd::fold_checksum(total), 0);
    let header = ok(TcpHeader::parse(&segment));
    assert_eq!(header.source_port, 1234);
    assert_eq!(header.destination_port, 80);
    assert_eq!(header.sequence, 1);
    assert_eq!(header.acknowledgement, 0);
    assert_eq!(header.header_len, 20);
    assert!(header.is_syn());
    assert!(!header.is_ack());
    assert!(!header.is_fin());
    assert_eq!(header.options, &[] as &[u8]);
    assert_eq!(header.payload, b"abc");
    assert!(matches!(
        TcpHeader::parse(&[0; 8]),
        Err(ProtoError::Incomplete)
    ));
    assert!(matches!(
        TcpHeader::parse(&[
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x40, 0, 0, 0, 0, 0, 0, 0
        ]),
        Err(ProtoError::Invalid(_))
    ));
    assert!(matches!(
        tcp_checksum(source, destination, &[0; 8]),
        Err(ProtoError::Incomplete)
    ));
}
