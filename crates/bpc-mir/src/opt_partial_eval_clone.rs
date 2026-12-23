use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirProgram, MirTerminator, MirVRegInfo};
use crate::opt_inline_remap::{remap_instr, remap_vreg};
use bpc_hir::FunctionId;
use std::collections::HashMap;

const MAX_SPECIALIZED: usize = 32;

type Key = (FunctionId, Vec<Option<u64>>);

pub struct Builder {
    next_id: usize,
    cache: HashMap<Key, FunctionId>,
    created: Vec<MirFunction>,
}

impl Builder {
    pub fn new(program: &MirProgram) -> Self {
        Self {
            next_id: next_function_id(program),
            cache: HashMap::new(),
            created: Vec::new(),
        }
    }

    pub fn is_full(&self) -> bool {
        self.created.len() >= MAX_SPECIALIZED
    }

    pub fn specialize(
        &mut self,
        id: FunctionId,
        target: &MirFunction,
        const_args: &[Option<u64>],
    ) -> Option<FunctionId> {
        let key = (id, const_args.to_vec());
        if let Some(existing) = self.cache.get(&key) {
            return Some(*existing);
        }
        if self.is_full() {
            return None;
        }
        let new_id = FunctionId::new(self.next_id);
        let clone = build_clone(target, const_args, new_id)?;
        self.next_id = self.next_id.saturating_add(1);
        self.cache.insert(key, new_id);
        self.created.push(clone);
        Some(new_id)
    }

    pub fn finish(self) -> Vec<MirFunction> {
        self.created
    }
}

fn next_function_id(program: &MirProgram) -> usize {
    let mut max = 0_usize;
    for function in &program.functions {
        max = max.max(function.id.index().saturating_add(1));
    }
    for (id, _) in &program.builtins {
        max = max.max(id.index().saturating_add(1));
    }
    max
}

fn build_clone(
    target: &MirFunction,
    const_args: &[Option<u64>],
    new_id: FunctionId,
) -> Option<MirFunction> {
    let mut clone = target.clone();
    clone.id = new_id;
    clone.name = format!("{}__pe_{}", target.name, new_id.index());
    let mut map = HashMap::new();
    let mut const_instrs = Vec::new();
    let mut params = Vec::new();
    let mut ranges = Vec::new();
    let mut min_lengths = Vec::new();
    for (index, param) in target.params.iter().enumerate() {
        if let Some(value) = const_args.get(index).copied().flatten() {
            let ty = target.vregs.get(param.index())?.ty.clone();
            let fresh = MirVReg::new(clone.vregs.len());
            clone.vregs.push(MirVRegInfo::plain(ty));
            map.insert(*param, fresh);
            const_instrs.push(MirInstr::Const {
                dest: fresh,
                value: MirConst::Int(value),
            });
        } else {
            params.push(*param);
            if let Some(range) = target.param_ranges.get(index) {
                ranges.push(*range);
            }
            if let Some(min) = target.param_min_lengths.get(index) {
                min_lengths.push(*min);
            }
        }
    }
    clone.params = params;
    clone.param_ranges = ranges;
    clone.param_min_lengths = min_lengths;
    for block in &mut clone.blocks {
        block.instrs = block
            .instrs
            .iter()
            .map(|instr| remap_instr(instr, &map, 0))
            .collect();
        remap_terminator(&mut block.terminator, &map);
    }
    insert_consts(&mut clone, const_instrs)?;
    Some(clone)
}

fn insert_consts(clone: &mut MirFunction, mut const_instrs: Vec<MirInstr>) -> Option<()> {
    if const_instrs.is_empty() {
        return Some(());
    }
    let entry = clone.entry.index();
    let block = clone.blocks.get_mut(entry)?;
    const_instrs.append(&mut block.instrs);
    block.instrs = const_instrs;
    Some(())
}

fn remap_terminator(terminator: &mut Option<MirTerminator>, map: &HashMap<MirVReg, MirVReg>) {
    match terminator {
        Some(MirTerminator::Branch { condition, .. }) => {
            *condition = remap_vreg(*condition, map);
        }
        Some(MirTerminator::Return(Some(value))) => {
            *value = remap_vreg(*value, map);
        }
        _ => {}
    }
}
