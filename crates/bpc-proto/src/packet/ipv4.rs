use super::{address, be16, ipv4_checksum};
use crate::ProtoError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ipv4Header<'a> {
    pub header_len: usize,
    pub total_len: usize,
    pub dscp_ecn: u8,
    pub identification: u16,
    pub flags_fragment: u16,
    pub ttl: u8,
    pub protocol: u8,
    pub checksum: u16,
    pub checksum_valid: bool,
    pub source: [u8; 4],
    pub destination: [u8; 4],
    pub options: &'a [u8],
    pub payload: &'a [u8],
}

impl<'a> Ipv4Header<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, ProtoError> {
        if data.len() < 20 {
            return Err(ProtoError::Incomplete);
        }
        let first = data.first().copied().unwrap_or(0);
        if first >> 4 != 4 {
            return Err(ProtoError::Invalid("ipv4 version"));
        }
        let header_len = usize::from(first & 0x0F).saturating_mul(4);
        if header_len < 20 {
            return Err(ProtoError::Invalid("ipv4 ihl"));
        }
        if data.len() < header_len {
            return Err(ProtoError::Incomplete);
        }
        let total_len = usize::from(be16(data, 2));
        if total_len < header_len {
            return Err(ProtoError::Invalid("ipv4 total length"));
        }
        if total_len > data.len() {
            return Err(ProtoError::Incomplete);
        }
        let header = data.get(..header_len).unwrap_or(data);
        let options = data.get(20..header_len).unwrap_or(&[]);
        let payload = data.get(header_len..total_len).unwrap_or(&[]);
        Ok(Self {
            header_len,
            total_len,
            dscp_ecn: data.get(1).copied().unwrap_or(0),
            identification: be16(data, 4),
            flags_fragment: be16(data, 6),
            ttl: data.get(8).copied().unwrap_or(0),
            protocol: data.get(9).copied().unwrap_or(0),
            checksum: be16(data, 10),
            checksum_valid: ipv4_checksum(header) == 0,
            source: address(data, 12),
            destination: address(data, 16),
            options,
            payload,
        })
    }

    pub const fn is_fragmented(&self) -> bool {
        (self.flags_fragment & 0x3FFF) != 0
    }
}
