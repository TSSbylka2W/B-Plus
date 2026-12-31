pub struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    pub fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    pub fn bool(&mut self, value: bool) {
        self.u8(u8::from(value));
    }

    pub fn u16(&mut self, value: u16) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn i32(&mut self, value: i32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn milli(&mut self, value: f32) {
        self.u16(milli_bits(value));
    }

    pub fn count(&mut self, value: u32) {
        self.u16(u16::try_from(value).unwrap_or(u16::MAX));
    }

    pub fn text(&mut self, value: &str, limit: usize) {
        let mut end = value.len().min(limit);
        while !value.is_char_boundary(end) {
            end = end.saturating_sub(1);
        }
        let slice = &value[..end];
        self.u8(u8::try_from(slice.len()).unwrap_or(0));
        self.bytes.extend_from_slice(slice.as_bytes());
    }

    pub fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

fn milli_bits(value: f32) -> u16 {
    if !value.is_finite() {
        return 32768;
    }
    let scaled = (value.clamp(-32.767, 32.767) * 1000.0).round();
    let parsed = format!("{scaled:.0}").parse::<i32>().unwrap_or(0);
    let signed = i16::try_from(parsed).unwrap_or(0);
    let biased = i32::from(signed) + 32768;
    u16::try_from(biased).unwrap_or(32768)
}

pub struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.offset.checked_add(count)?;
        let slice = self.bytes.get(self.offset..end)?;
        self.offset = end;
        Some(slice)
    }

    pub fn u8(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    pub fn bool(&mut self) -> Option<bool> {
        Some(self.u8()? >= 1)
    }

    pub fn u16(&mut self) -> Option<u16> {
        let raw: [u8; 2] = self.take(2)?.try_into().ok()?;
        Some(u16::from_le_bytes(raw))
    }

    pub fn u32(&mut self) -> Option<u32> {
        let raw: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(u32::from_le_bytes(raw))
    }

    pub fn i32(&mut self) -> Option<i32> {
        let raw: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(i32::from_le_bytes(raw))
    }

    pub fn u64(&mut self) -> Option<u64> {
        let raw: [u8; 8] = self.take(8)?.try_into().ok()?;
        Some(u64::from_le_bytes(raw))
    }

    pub fn milli(&mut self) -> Option<f32> {
        let biased = i32::from(self.u16()?);
        let signed = i16::try_from(biased - 32768).ok()?;
        Some(f32::from(signed) / 1000.0)
    }

    pub fn floats<const N: usize>(&mut self) -> Option<[f32; N]> {
        let mut out = [0.0_f32; N];
        for slot in &mut out {
            *slot = self.milli()?;
        }
        Some(out)
    }

    pub fn text(&mut self) -> Option<String> {
        let len = usize::from(self.u8()?);
        let raw = self.take(len)?;
        String::from_utf8(raw.to_vec()).ok()
    }
}
