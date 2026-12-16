mod ipv4;
mod tcp;
mod udp;

pub use ipv4::Ipv4Header;
pub use tcp::TcpHeader;
pub use udp::UdpHeader;

use crate::ProtoError;
use bpc_sys::simd;

pub const IPPROTO_TCP: u8 = 6;
pub const IPPROTO_UDP: u8 = 17;

pub fn ipv4_checksum(header: &[u8]) -> u16 {
    simd::internet_checksum(header)
}

pub fn pseudo_header_sum(
    source: [u8; 4],
    destination: [u8; 4],
    protocol: u8,
    length: usize,
) -> u32 {
    let mut bytes = [0_u8; 12];
    bytes[0..4].copy_from_slice(&source);
    bytes[4..8].copy_from_slice(&destination);
    bytes[9] = protocol;
    let length = u16::try_from(length).unwrap_or(u16::MAX);
    bytes[10..12].copy_from_slice(&length.to_be_bytes());
    simd::internet_sum(&bytes)
}

pub fn udp_checksum(
    source: [u8; 4],
    destination: [u8; 4],
    segment: &[u8],
) -> Result<u16, ProtoError> {
    if segment.len() < 8 {
        return Err(ProtoError::Incomplete);
    }
    let mut sum = pseudo_header_sum(source, destination, IPPROTO_UDP, segment.len());
    sum = sum.wrapping_add(simd::internet_sum(&segment[..6]));
    sum = sum.wrapping_add(simd::internet_sum(&segment[8..]));
    let checksum = simd::fold_checksum(sum);
    Ok(if checksum == 0 { 0xFFFF } else { checksum })
}

pub fn tcp_checksum(
    source: [u8; 4],
    destination: [u8; 4],
    segment: &[u8],
) -> Result<u16, ProtoError> {
    if segment.len() < 20 {
        return Err(ProtoError::Incomplete);
    }
    let mut sum = pseudo_header_sum(source, destination, IPPROTO_TCP, segment.len());
    sum = sum.wrapping_add(simd::internet_sum(&segment[..16]));
    sum = sum.wrapping_add(simd::internet_sum(&segment[18..]));
    Ok(simd::fold_checksum(sum))
}

fn be16(data: &[u8], offset: usize) -> u16 {
    let high = data.get(offset).copied().unwrap_or(0);
    let low = data.get(offset.saturating_add(1)).copied().unwrap_or(0);
    u16::from_be_bytes([high, low])
}

fn be32(data: &[u8], offset: usize) -> u32 {
    let a = u32::from(be16(data, offset));
    let b = u32::from(be16(data, offset.saturating_add(2)));
    (a << 16) | b
}

fn address(data: &[u8], offset: usize) -> [u8; 4] {
    [
        data.get(offset).copied().unwrap_or(0),
        data.get(offset.saturating_add(1)).copied().unwrap_or(0),
        data.get(offset.saturating_add(2)).copied().unwrap_or(0),
        data.get(offset.saturating_add(3)).copied().unwrap_or(0),
    ]
}
