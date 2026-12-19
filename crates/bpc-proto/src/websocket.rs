use crate::ProtoError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Opcode {
    Continuation,
    Text,
    Binary,
    Close,
    Ping,
    Pong,
}

impl Opcode {
    pub fn from_byte(byte: u8) -> Result<Self, ProtoError> {
        match byte {
            0x0 => Ok(Self::Continuation),
            0x1 => Ok(Self::Text),
            0x2 => Ok(Self::Binary),
            0x8 => Ok(Self::Close),
            0x9 => Ok(Self::Ping),
            0xA => Ok(Self::Pong),
            _ => Err(ProtoError::Invalid("unknown websocket opcode")),
        }
    }

    pub const fn as_byte(self) -> u8 {
        match self {
            Self::Continuation => 0x0,
            Self::Text => 0x1,
            Self::Binary => 0x2,
            Self::Close => 0x8,
            Self::Ping => 0x9,
            Self::Pong => 0xA,
        }
    }

    pub const fn is_control(self) -> bool {
        matches!(self, Self::Close | Self::Ping | Self::Pong)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Frame<'a> {
    pub fin: bool,
    pub opcode: Opcode,
    pub masked: bool,
    pub mask_key: Option<[u8; 4]>,
    pub payload: &'a [u8],
}

#[derive(Clone, Copy)]
struct Header {
    fin: bool,
    opcode: Opcode,
    masked: bool,
    mask_key: Option<[u8; 4]>,
    payload_len: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameBuilder<'a> {
    fin: bool,
    opcode: Opcode,
    mask: Option<[u8; 4]>,
    payload: &'a [u8],
}

impl<'a> Frame<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, ProtoError> {
        let (header, offset) = parse_header(data)?;
        let end = offset
            .checked_add(header.payload_len)
            .ok_or(ProtoError::Invalid("frame length overflow"))?;
        let payload = data.get(offset..end).ok_or(ProtoError::Incomplete)?;
        Ok(Self {
            fin: header.fin,
            opcode: header.opcode,
            masked: header.masked,
            mask_key: header.mask_key,
            payload,
        })
    }

    pub fn parse_mut(data: &'a mut [u8]) -> Result<Self, ProtoError> {
        let (header, offset) = parse_header(data)?;
        let end = offset
            .checked_add(header.payload_len)
            .ok_or(ProtoError::Invalid("frame length overflow"))?;
        let payload = data.get_mut(offset..end).ok_or(ProtoError::Incomplete)?;
        if let Some(key) = header.mask_key {
            unmask_in_place(payload, key);
        }
        Ok(Self {
            fin: header.fin,
            opcode: header.opcode,
            masked: false,
            mask_key: None,
            payload,
        })
    }

    pub const fn payload_len(&self) -> usize {
        self.payload.len()
    }

    pub fn total_len(&self) -> usize {
        let header: usize = if self.payload.len() <= 125 {
            2
        } else if u16::try_from(self.payload.len()).is_ok() {
            4
        } else {
            10
        };
        let mask = if self.masked { 4 } else { 0 };
        header
            .saturating_add(mask)
            .saturating_add(self.payload.len())
    }
}

impl<'a> FrameBuilder<'a> {
    pub const fn new(opcode: Opcode, payload: &'a [u8]) -> Self {
        Self {
            fin: true,
            opcode,
            mask: None,
            payload,
        }
    }

    pub fn fin(mut self, fin: bool) -> Result<Self, ProtoError> {
        if self.opcode.is_control() && !fin {
            return Err(ProtoError::Invalid("fragmented control frame"));
        }
        self.fin = fin;
        Ok(self)
    }

    #[must_use]
    pub const fn mask(mut self, key: [u8; 4]) -> Self {
        self.mask = Some(key);
        self
    }

    pub fn write_to<'b>(&self, buf: &'b mut [u8]) -> Result<&'b [u8], ProtoError> {
        if self.opcode.is_control() && self.payload.len() > 125 {
            return Err(ProtoError::Invalid("control frame too large"));
        }
        let mut pos = 0_usize;
        let first = (u8::from(self.fin) << 7) | self.opcode.as_byte();
        push(buf, &mut pos, &[first])?;
        let mask_bit = if self.mask.is_some() { 0x80_u8 } else { 0 };
        let length = self.payload.len();
        if length <= 125 {
            let code = u8::try_from(length).unwrap_or(0) | mask_bit;
            push(buf, &mut pos, &[code])?;
        } else if u16::try_from(length).is_ok() {
            push(buf, &mut pos, &[0x7E | mask_bit])?;
            let extended = u16::try_from(length).unwrap_or(u16::MAX);
            push(buf, &mut pos, &extended.to_be_bytes())?;
        } else {
            push(buf, &mut pos, &[0x7F | mask_bit])?;
            let extended = u64::try_from(length).unwrap_or(u64::MAX);
            push(buf, &mut pos, &extended.to_be_bytes())?;
        }
        if let Some(key) = self.mask {
            push(buf, &mut pos, &key)?;
            for (index, &byte) in self.payload.iter().enumerate() {
                let mask = key.get(index % 4).copied().unwrap_or(0);
                push(buf, &mut pos, &[byte ^ mask])?;
            }
        } else {
            push(buf, &mut pos, self.payload)?;
        }
        Ok(&buf[..pos])
    }
}

fn parse_header(data: &[u8]) -> Result<(Header, usize), ProtoError> {
    let first = *data.first().ok_or(ProtoError::Incomplete)?;
    let second = *data.get(1).ok_or(ProtoError::Incomplete)?;
    if first & 0x70 != 0 {
        return Err(ProtoError::Invalid("reserved websocket bits"));
    }
    let fin = first & 0x80 != 0;
    let opcode = Opcode::from_byte(first & 0x0F)?;
    let masked = second & 0x80 != 0;
    let length_code = second & 0x7F;
    let mut offset = 2_usize;
    let payload_len = match length_code {
        0..=125 => usize::from(length_code),
        126 => {
            let end = offset.checked_add(2).ok_or(ProtoError::Incomplete)?;
            let bytes = data.get(offset..end).ok_or(ProtoError::Incomplete)?;
            offset = end;
            let value = u16::from_be_bytes([bytes[0], bytes[1]]);
            if value < 126 {
                return Err(ProtoError::Invalid("non-minimal frame length"));
            }
            usize::from(value)
        }
        127 => {
            let end = offset.checked_add(8).ok_or(ProtoError::Incomplete)?;
            let bytes = data.get(offset..end).ok_or(ProtoError::Incomplete)?;
            offset = end;
            let array = <[u8; 8]>::try_from(bytes)
                .map_err(|_| ProtoError::Invalid("invalid frame length"))?;
            let value = u64::from_be_bytes(array);
            if u16::try_from(value).is_ok() {
                return Err(ProtoError::Invalid("non-minimal frame length"));
            }
            usize::try_from(value).map_err(|_| ProtoError::Unsupported("frame too large"))?
        }
        _ => return Err(ProtoError::Invalid("invalid frame length")),
    };
    if opcode.is_control() && (!fin || payload_len > 125) {
        return Err(ProtoError::Invalid("invalid control frame"));
    }
    let mask_key = if masked {
        let end = offset.checked_add(4).ok_or(ProtoError::Incomplete)?;
        let bytes = data.get(offset..end).ok_or(ProtoError::Incomplete)?;
        offset = end;
        Some([bytes[0], bytes[1], bytes[2], bytes[3]])
    } else {
        None
    };
    Ok((
        Header {
            fin,
            opcode,
            masked,
            mask_key,
            payload_len,
        },
        offset,
    ))
}

fn push(buf: &mut [u8], pos: &mut usize, bytes: &[u8]) -> Result<(), ProtoError> {
    let end = pos
        .checked_add(bytes.len())
        .ok_or(ProtoError::BufferTooSmall)?;
    let target = buf.get_mut(*pos..end).ok_or(ProtoError::BufferTooSmall)?;
    target.copy_from_slice(bytes);
    *pos = end;
    Ok(())
}

fn unmask_in_place(payload: &mut [u8], key: [u8; 4]) {
    for (index, byte) in payload.iter_mut().enumerate() {
        let mask = key.get(index % 4).copied().unwrap_or(0);
        *byte ^= mask;
    }
}
