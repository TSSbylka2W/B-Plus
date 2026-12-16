use super::be16;
use crate::ProtoError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UdpHeader<'a> {
    pub source_port: u16,
    pub destination_port: u16,
    pub length: u16,
    pub checksum: u16,
    pub payload: &'a [u8],
}

impl<'a> UdpHeader<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, ProtoError> {
        if data.len() < 8 {
            return Err(ProtoError::Incomplete);
        }
        let length = be16(data, 4);
        let length_usize = usize::from(length);
        if length_usize < 8 {
            return Err(ProtoError::Invalid("udp length"));
        }
        if length_usize > data.len() {
            return Err(ProtoError::Incomplete);
        }
        let payload = data.get(8..length_usize).unwrap_or(&[]);
        Ok(Self {
            source_port: be16(data, 0),
            destination_port: be16(data, 2),
            length,
            checksum: be16(data, 6),
            payload,
        })
    }
}
