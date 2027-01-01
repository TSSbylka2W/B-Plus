use crate::ids::MirBlockId;
use crate::ir::{MirBlock, MirFunction, MirProgram, MirTerminator};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::Path;

const PROFILE_MAGIC: &[u8; 4] = b"BPP1";
const PROFILE_HEADER: usize = 12;

fn read_u32(bytes: &[u8], offset: usize) -> Option<usize> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    let raw: [u8; 4] = slice.try_into().ok()?;
    usize::try_from(u32::from_le_bytes(raw)).ok()
}

pub fn load_profile(path: &Path) -> Result<Profile, String> {
    let data = std::fs::read(path).map_err(|error| format!("profile read failed: {error}"))?;
    if data.len() < PROFILE_HEADER || data.get(0..4) != Some(PROFILE_MAGIC.as_slice()) {
        return Err("profile header is invalid".to_owned());
    }
    let meta_len = read_u32(&data, 4).ok_or_else(|| "profile meta length".to_owned())?;
    let count = read_u32(&data, 8).ok_or_else(|| "profile count".to_owned())?;
    let meta_end = PROFILE_HEADER
        .checked_add(meta_len)
        .ok_or_else(|| "profile meta overflow".to_owned())?;
    let counts_bytes = count
        .checked_mul(8)
        .and_then(|value| meta_end.checked_add(value))
        .ok_or_else(|| "profile counts overflow".to_owned())?;
    if data.len() < counts_bytes {
        return Err("profile file is truncated".to_owned());
    }
    let meta = data
        .get(PROFILE_HEADER..meta_end)
        .ok_or_else(|| "profile meta slice".to_owned())?;
    let counts = data
        .get(meta_end..counts_bytes)
        .ok_or_else(|| "profile counts slice".to_owned())?;
    let mut profile = Profile::new();
    for (slot, line) in meta.split(|byte| *byte == b'\n').enumerate() {
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split(|byte| *byte == b'\t');
        let name = parts.next().unwrap_or_default();
        let index = parts.next().unwrap_or_default();
        let name = std::str::from_utf8(name).map_err(|_| "profile name utf8".to_owned())?;
        let index = std::str::from_utf8(index)
            .map_err(|_| "profile index utf8".to_owned())?
            .parse::<usize>()
            .map_err(|_| "profile index parse".to_owned())?;
        let hit = counts
            .get(slot.saturating_mul(8)..slot.saturating_mul(8).saturating_add(8))
            .and_then(|slice| <[u8; 8]>::try_from(slice).ok())
            .map_or(0, u64::from_le_bytes);
        let hits = profile.functions.entry(name.to_owned()).or_default();
        if hits.len() <= index {
            hits.resize(index.saturating_add(1), 0);
        }
        if let Some(cell) = hits.get_mut(index) {
            *cell = cell.saturating_add(hit);
        }
    }
    Ok(profile)
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Profile {
    pub functions: HashMap<String, Vec<u64>>,
}

impl Profile {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn hits(&self, function: &str) -> Option<&[u64]> {
        self.functions.get(function).map(Vec::as_slice)
    }
}

pub fn apply_profile(program: &mut MirProgram, profile: &Profile) -> usize {
    let mut changed = 0_usize;
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        let Some(hits) = profile.hits(&function.name) else {
            continue;
        };
        if reorder_blocks(function, hits) {
            changed = changed.saturating_add(1);
        }
    }
    changed
}

pub fn reorder_blocks(function: &mut MirFunction, hits: &[u64]) -> bool {
    let count = function.blocks.len();
    if count < 2 || hits.iter().all(|value| *value == 0) {
        return false;
    }
    let entry = function.entry.index();
    if entry >= count {
        return false;
    }
    let mut rest: Vec<usize> = (0..count).filter(|index| *index != entry).collect();
    rest.sort_by_key(|index| (Reverse(hits.get(*index).copied().unwrap_or(0)), *index));
    let mut order = Vec::with_capacity(count);
    order.push(entry);
    order.extend(rest);
    if order.iter().enumerate().all(|(new, old)| new == *old) {
        return false;
    }
    let mut remap = vec![MirBlockId::new(0); count];
    for (new_index, old_index) in order.iter().enumerate() {
        if let Some(slot) = remap.get_mut(*old_index) {
            *slot = MirBlockId::new(new_index);
        }
    }
    let old_blocks = std::mem::take(&mut function.blocks);
    let mut slots: Vec<Option<MirBlock>> = old_blocks.into_iter().map(Some).collect();
    let mut blocks = Vec::with_capacity(count);
    for old_index in &order {
        let Some(mut block) = slots.get_mut(*old_index).and_then(Option::take) else {
            return false;
        };
        remap_terminator(&mut block.terminator, &remap);
        blocks.push(block);
    }
    function.blocks = blocks;
    function.entry = remap
        .get(entry)
        .copied()
        .unwrap_or_else(|| MirBlockId::new(0));
    true
}

fn remap_terminator(terminator: &mut Option<MirTerminator>, remap: &[MirBlockId]) {
    let Some(current) = terminator.as_mut() else {
        return;
    };
    let map = |id: MirBlockId| remap.get(id.index()).copied().unwrap_or(id);
    match current {
        MirTerminator::Goto(target) => *target = map(*target),
        MirTerminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            *then_block = map(*then_block);
            *else_block = map(*else_block);
        }
        MirTerminator::Return(_) | MirTerminator::Unreachable => {}
    }
}
