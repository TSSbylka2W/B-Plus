use crate::error::VmError;
use bpc_typecheck::Ty;

const MEMORY_LIMIT: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct Memory {
    bytes: Vec<u8>,
}

impl Memory {
    pub fn new() -> Self {
        Self { bytes: vec![0] }
    }

    fn extend_to(&mut self, end: usize) -> Result<(), VmError> {
        if end > MEMORY_LIMIT {
            return Err(VmError::new("VM memory limit exceeded"));
        }
        if end > self.bytes.len() {
            self.bytes.resize(end, 0);
        }
        Ok(())
    }

    pub fn try_alloc_bytes_aligned(&mut self, count: usize, align: usize) -> Result<u64, VmError> {
        let align = align.max(1);
        let remainder = self.bytes.len() % align;
        let aligned = if remainder == 0 {
            self.bytes.len()
        } else {
            self.bytes.len().saturating_add(align - remainder)
        };
        let total = aligned
            .checked_add(count.max(1))
            .ok_or_else(|| VmError::new("VM memory limit exceeded"))?;
        self.extend_to(total)?;
        Ok(u64::try_from(aligned).unwrap_or(u64::MAX))
    }

    pub fn alloc_bytes(&mut self, count: usize) -> u64 {
        let align = if count >= 64 { 64 } else { 8 };
        self.alloc_bytes_aligned(count.max(align), align)
    }

    pub fn alloc_bytes_aligned(&mut self, count: usize, align: usize) -> u64 {
        self.try_alloc_bytes_aligned(count, align).unwrap_or(0)
    }

    fn offset(&mut self, address: u64, extra: usize) -> Result<usize, VmError> {
        let base = usize::try_from(address)
            .map_err(|_| VmError::new("address does not fit in host memory"))?;
        let total = base
            .checked_add(extra)
            .ok_or_else(|| VmError::new("address overflow"))?;
        if total >= self.bytes.len() {
            let end = total
                .checked_add(1)
                .ok_or_else(|| VmError::new("address overflow"))?;
            self.extend_to(end)?;
        }
        Ok(base)
    }

    pub fn load(&mut self, address: u64) -> Result<u64, VmError> {
        self.load_typed(address, &Ty::Int(bpc_typecheck::IntKind::U64), false)
    }

    pub fn load_typed(&mut self, address: u64, ty: &Ty, force_be: bool) -> Result<u64, VmError> {
        let size = scalar_bytes(ty);
        let base = self.offset(address, size)?;
        let end = base
            .checked_add(size)
            .ok_or_else(|| VmError::new("address overflow"))?;
        self.extend_to(end)?;
        let slice = &self.bytes[base..end];
        let mut value = 0_u64;
        if force_be {
            for &byte in slice {
                value = (value << 8) | u64::from(byte);
            }
        } else {
            for (index, &byte) in slice.iter().enumerate() {
                value |= u64::from(byte) << (index * 8);
            }
            if ty.scalar_is_signed() && size < 8 {
                let shift = (8 - size) * 8;
                value = ((value << shift).cast_signed() >> shift).cast_unsigned();
            }
            if matches!(ty, Ty::F32) {
                let bits = u32::try_from(value & 0xFFFF_FFFF).unwrap_or(0);
                value = f64::from(f32::from_bits(bits)).to_bits();
            }
        }
        Ok(value)
    }

    pub fn store_typed(
        &mut self,
        address: u64,
        value: u64,
        ty: &Ty,
        force_be: bool,
    ) -> Result<(), VmError> {
        let size = scalar_bytes(ty);
        let base = self.offset(address, size)?;
        let end = base
            .checked_add(size)
            .ok_or_else(|| VmError::new("address overflow"))?;
        self.extend_to(end)?;
        let value = if matches!(ty, Ty::F32) {
            u64::from(crate::f32_bits::from_f64_bits(value))
        } else {
            value
        };
        if force_be {
            let bytes = value.to_be_bytes();
            self.bytes[base..end].copy_from_slice(&bytes[8 - size..]);
        } else {
            let bytes = value.to_le_bytes();
            self.bytes[base..end].copy_from_slice(&bytes[..size]);
        }
        Ok(())
    }

    pub fn copy_bytes(&mut self, dest: u64, source: u64, count: usize) -> Result<(), VmError> {
        if count == 0 {
            return Ok(());
        }
        let dest = usize::try_from(dest).map_err(|_| VmError::new("copy destination invalid"))?;
        let source = usize::try_from(source).map_err(|_| VmError::new("copy source invalid"))?;
        let dest_end = dest
            .checked_add(count)
            .ok_or_else(|| VmError::new("copy destination overflow"))?;
        let source_end = source
            .checked_add(count)
            .ok_or_else(|| VmError::new("copy source overflow"))?;
        let end = dest_end.max(source_end);
        self.extend_to(end)?;
        self.bytes.copy_within(source..source_end, dest);
        Ok(())
    }

    pub fn zero_bytes(&mut self, address: u64, count: usize) -> Result<(), VmError> {
        if count == 0 {
            return Ok(());
        }
        let base = usize::try_from(address).map_err(|_| VmError::new("zero address invalid"))?;
        let end = base
            .checked_add(count)
            .ok_or_else(|| VmError::new("zero address overflow"))?;
        self.extend_to(end)?;
        self.bytes[base..end].fill(0);
        Ok(())
    }

    pub fn read_bytes(&mut self, address: u64, count: usize) -> Result<Vec<u8>, VmError> {
        let base = self.offset(address, count)?;
        let end = base
            .checked_add(count)
            .ok_or_else(|| VmError::new("address overflow"))?;
        let slice = self
            .bytes
            .get(base..end)
            .ok_or_else(|| VmError::new("address range is out of bounds"))?;
        Ok(slice.to_vec())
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
        let end = base
            .checked_add(bytes.len())
            .ok_or_else(|| VmError::new("address overflow"))?;
        self.extend_to(end)?;
        self.bytes[base..end].copy_from_slice(bytes);
        Ok(())
    }
}

fn scalar_bytes(ty: &Ty) -> usize {
    let size = ty.scalar_size().unwrap_or(8);
    usize::try_from(size).unwrap_or(8).clamp(1, 8)
}

#[cfg(test)]
mod tests {
    use super::Memory;
    use bpc_typecheck::{IntKind, Ty};

    #[test]
    fn stores_and_loads_big_endian_values() {
        let mut memory = Memory::new();
        let address = memory.alloc_bytes_aligned(4, 4);
        let ty = Ty::Int(IntKind::BeU32);
        assert!(memory.store_typed(address, 0x0102_0304, &ty, true).is_ok());
        assert_eq!(
            memory.load_typed(address, &Ty::Int(IntKind::U32), false),
            Ok(0x0403_0201)
        );
        assert_eq!(memory.load_typed(address, &ty, true), Ok(0x0102_0304));
        assert!(
            memory
                .write_bytes(address, &[0xAA, 0xBB, 0xCC, 0xDD])
                .is_ok()
        );
        assert_eq!(memory.load_typed(address, &ty, true), Ok(0xAABB_CCDD));
        assert!(
            memory
                .store_typed(address, 0x0102, &Ty::Int(IntKind::BeU16), true)
                .is_ok()
        );
        assert_eq!(
            memory.load_typed(address, &Ty::Int(IntKind::BeU16), true),
            Ok(0x0102)
        );
    }

    #[test]
    fn copies_and_zeroes_byte_ranges() {
        let mut memory = Memory::new();
        let source = memory.alloc_bytes_aligned(4, 4);
        let dest = memory.alloc_bytes_aligned(4, 4);
        assert!(memory.write_bytes(source, &[1, 2, 3, 4]).is_ok());
        assert!(memory.copy_bytes(dest, source, 4).is_ok());
        assert_eq!(
            memory.load_typed(dest, &Ty::Int(IntKind::U32), false),
            Ok(0x0403_0201)
        );
        assert!(memory.zero_bytes(dest, 2).is_ok());
        assert_eq!(
            memory.load_typed(dest, &Ty::Int(IntKind::U32), false),
            Ok(0x0403_0000)
        );
    }
}
