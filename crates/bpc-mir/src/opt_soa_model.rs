use crate::ids::{MirSlotId, MirVReg};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FieldLayout {
    pub old_offset: u64,
    pub size: u64,
    pub scale: u32,
    pub array_offset: u64,
}

#[derive(Clone, Debug)]
pub struct SlotLayout {
    pub slot: MirSlotId,
    pub elem_size: u64,
    pub count: u64,
    pub slot_bytes: u64,
    pub fields: Vec<FieldLayout>,
}

impl SlotLayout {
    pub fn field_at(&self, offset: u64) -> Option<&FieldLayout> {
        self.fields.iter().find(|field| field.old_offset == offset)
    }

    pub fn check_bounds(&self, offset: i64, length: u64) -> Option<u64> {
        if offset < 0 {
            return None;
        }
        let start = u64::try_from(offset).ok()?;
        let end = start.checked_add(length)?;
        if end > self.slot_bytes {
            return None;
        }
        Some(start)
    }

    pub fn constant_field(&self, offset: u64, width: u64) -> Option<(&FieldLayout, u64)> {
        if width == 0 {
            return None;
        }
        let record = offset / self.elem_size;
        if record >= self.count {
            return None;
        }
        let field = self.field_at(offset % self.elem_size)?;
        if field.size != width {
            return None;
        }
        Some((field, record))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Prologue {
    pub block: usize,
    pub prefix_end: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PrologueState {
    Unwritten,
    Region(Prologue),
}

impl PrologueState {
    pub fn region(self) -> Option<Prologue> {
        match self {
            Self::Unwritten => None,
            Self::Region(prologue) => Some(prologue),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Rewrite {
    Dynamic {
        base: MirVReg,
        index: MirVReg,
        field: FieldLayout,
    },
    Constant {
        base: MirVReg,
        offset: u64,
    },
}

#[derive(Clone, Debug)]
pub struct SoaPlan {
    pub rewrites: Vec<(usize, usize, Rewrite)>,
}

#[derive(Default)]
pub struct SlotInfo {
    pub indexed_blocks: Vec<usize>,
    pub access_blocks: Vec<usize>,
    pub indexed_ops: Vec<(usize, usize)>,
    pub unindexed_writes: Vec<(usize, usize)>,
    pub unindexed_reads: Vec<(usize, usize)>,
}

impl SlotInfo {
    pub fn mark_block(&mut self, block: usize) {
        if !self.access_blocks.contains(&block) {
            self.access_blocks.push(block);
        }
    }

    pub fn mark_indexed(&mut self, block: usize, index: usize) {
        if !self.indexed_blocks.contains(&block) {
            self.indexed_blocks.push(block);
        }
        self.mark_block(block);
        self.indexed_ops.push((block, index));
    }
}
