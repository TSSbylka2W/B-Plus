use super::{be16, be32};
use crate::ProtoError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TcpHeader<'a> {
    pub source_port: u16,
    pub destination_port: u16,
    pub sequence: u32,
    pub acknowledgement: u32,
    pub header_len: usize,
    pub flags: u8,
    pub window: u16,
    pub checksum: u16,
    pub urgent: u16,
    pub options: &'a [u8],
    pub payload: &'a [u8],
}

impl<'a> TcpHeader<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, ProtoError> {
        if data.len() < 20 {
            return Err(ProtoError::Incomplete);
        }
        let offset = data.get(12).copied().unwrap_or(0);
        let header_len = usize::from(offset >> 4).saturating_mul(4);
        if header_len < 20 {
            return Err(ProtoError::Invalid("tcp data offset"));
        }
        if header_len > data.len() {
            return Err(ProtoError::Incomplete);
        }
        let options = data.get(20..header_len).unwrap_or(&[]);
        let payload = data.get(header_len..).unwrap_or(&[]);
        Ok(Self {
            source_port: be16(data, 0),
            destination_port: be16(data, 2),
            sequence: be32(data, 4),
            acknowledgement: be32(data, 8),
            header_len,
            flags: data.get(13).copied().unwrap_or(0),
            window: be16(data, 14),
            checksum: be16(data, 16),
            urgent: be16(data, 18),
            options,
            payload,
        })
    }

    pub const fn is_syn(&self) -> bool {
        (self.flags & 0x02) != 0
    }

    pub const fn is_ack(&self) -> bool {
        (self.flags & 0x10) != 0
    }

    pub const fn is_fin(&self) -> bool {
        (self.flags & 0x01) != 0
    }
}
