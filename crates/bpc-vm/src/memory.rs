use crate::error::VmError;

#[derive(Clone, Debug, Default)]
pub struct Memory {
    bytes: Vec<u8>,
}

impl Memory {
    pub fn new() -> Self {
        Self { bytes: vec![0] }
    }

    pub fn alloc_words(&mut self, words: u32) -> u64 {
        let count = usize::try_from(words).unwrap_or(0).saturating_mul(8).max(8);
        self.alloc_bytes(count)
    }

    pub fn alloc_bytes(&mut self, count: usize) -> u64 {
        let aligned = (self.bytes.len() + 7) & !7;
        self.bytes.resize(aligned.saturating_add(count).max(8), 0);
        u64::try_from(aligned).unwrap_or(u64::MAX)
    }

    pub fn end_address(&self) -> u64 {
        u64::try_from(self.bytes.len()).unwrap_or(u64::MAX)
    }

    pub fn reserve(&mut self, end: u64) {
        let end = usize::try_from(end).unwrap_or(usize::MAX);
        if end > self.bytes.len() {
            self.bytes.resize(end, 0);
        }
    }

    fn offset(&mut self, address: u64, extra: usize) -> Result<usize, VmError> {
        let base = usize::try_from(address)
            .map_err(|_| VmError::new("address does not fit in host memory"))?;
        let total = base
            .checked_add(extra)
            .ok_or_else(|| VmError::new("address overflow"))?;
        if total >= self.bytes.len() {
            self.bytes.resize(total.saturating_add(1), 0);
        }
        Ok(base)
    }

    pub fn load(&mut self, address: u64) -> Result<u64, VmError> {
        let base = self.offset(address, 8)?;
        let end = base + 8;
        if end > self.bytes.len() {
            self.bytes.resize(end, 0);
        }
        let mut value = [0_u8; 8];
        value.copy_from_slice(&self.bytes[base..end]);
        Ok(u64::from_le_bytes(value))
    }

    pub fn store(&mut self, address: u64, value: u64) -> Result<(), VmError> {
        let base = self.offset(address, 8)?;
        let end = base + 8;
        if end > self.bytes.len() {
            self.bytes.resize(end, 0);
        }
        self.bytes[base..end].copy_from_slice(&value.to_le_bytes());
        Ok(())
    }

    pub fn c_string(&self, address: u64) -> Result<Vec<u8>, VmError> {
        let base =
            usize::try_from(address).map_err(|_| VmError::new("string address is invalid"))?;
        if base >= self.bytes.len() {
            return Err(VmError::new("string address is out of range"));
        }
        let mut end = base;
        while end < self.bytes.len() && self.bytes[end] != 0 {
            end += 1;
        }
        Ok(self.bytes[base..end].to_vec())
    }

    pub fn write_bytes(&mut self, address: u64, bytes: &[u8]) -> Result<(), VmError> {
        let base = self.offset(address, bytes.len())?;
        let end = base + bytes.len();
        if end > self.bytes.len() {
            self.bytes.resize(end, 0);
        }
        self.bytes[base..end].copy_from_slice(bytes);
        Ok(())
    }
}
