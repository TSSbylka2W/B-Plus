use crate::analysis::dest_of;
use crate::ssa_cfg::{cfg, dom_children, dominance_frontiers};
use crate::ssa_live::live_in;
use bpc_mir::{MirFunction, MirInstr};
use std::collections::BTreeSet;

pub fn ssa_dest(instr: &MirInstr) -> Option<usize> {
    match instr {
        MirInstr::VectorBinary { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::ShuffleLut { .. } => None,
        _ => dest_of(instr).map(|dest| dest.index()),
    }
}

#[derive(Clone)]
pub struct Phi {
    pub var: usize,
    pub name: String,
}

pub struct SsaPlan {
    pub promoted: Vec<bool>,
    pub storage: Vec<bool>,
    pub phis: Vec<Vec<Phi>>,
    pub preds: Vec<Vec<usize>>,
    pub entry: Vec<Vec<Option<String>>>,
    defs: Vec<Vec<Option<String>>>,
    def_vars: Vec<Vec<Option<usize>>>,
    pub exit: Vec<Vec<Option<String>>>,
}

const MAX_SSA_BLOCKS: usize = 96;
const MAX_SSA_WORK: usize = 16_384;

impl SsaPlan {
    fn unpromoted(function: &MirFunction) -> Self {
        let vars = function.vregs.len();
        let blocks = function.blocks.len();
        let mut storage = vec![false; vars];
        for param in &function.params {
            if param.index() < vars {
                storage[param.index()] = true;
            }
        }
        if let Some(sret) = function.sret
            && sret.index() < vars
        {
            storage[sret.index()] = true;
        }
        for block in &function.blocks {
            for instr in &block.instrs {
                if let Some(dest) = ssa_dest(instr)
                    && dest < vars
                {
                    storage[dest] = true;
                }
            }
        }
        Self {
            promoted: vec![false; vars],
            storage,
            phis: vec![Vec::new(); blocks],
            preds: vec![Vec::new(); blocks],
            entry: vec![Vec::new(); blocks],
            defs: vec![Vec::new(); blocks],
            def_vars: vec![Vec::new(); blocks],
            exit: vec![Vec::new(); blocks],
        }
    }

    pub fn build(function: &MirFunction) -> Self {
        let vars = function.vregs.len();
        let blocks = function.blocks.len();
        if blocks > MAX_SSA_BLOCKS || blocks.saturating_mul(vars) > MAX_SSA_WORK {
            return Self::unpromoted(function);
        }
        let (preds, dom) = cfg(function);
        let children = dom_children(&dom);
        let mut promoted = vec![false; vars];
        let mut storage = vec![false; vars];
        let mut def_blocks: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); vars];
        let mut params: Vec<Option<String>> = vec![None; vars];
        for (position, param) in function.params.iter().enumerate() {
            if param.index() < vars {
                params[param.index()] = Some(format!("%p{position}"));
                promoted[param.index()] = true;
                storage[param.index()] = true;
                def_blocks[param.index()].insert(function.entry.index());
            }
        }
        if let Some(sret) = function.sret
            && sret.index() < vars
        {
            params[sret.index()] = Some(format!("%p{}", function.params.len()));
            promoted[sret.index()] = true;
            storage[sret.index()] = true;
            def_blocks[sret.index()].insert(function.entry.index());
        }
        let mut defs = vec![Vec::new(); blocks];
        let mut def_vars = vec![Vec::new(); blocks];
        for (block_index, block) in function.blocks.iter().enumerate() {
            defs[block_index] = vec![None; block.instrs.len()];
            def_vars[block_index] = vec![None; block.instrs.len()];
            for instr in &block.instrs {
                if let Some(dest) = ssa_dest(instr)
                    && dest < vars
                {
                    promoted[dest] = true;
                    storage[dest] = true;
                    def_blocks[dest].insert(block_index);
                }
            }
        }
        let df = dominance_frontiers(&preds, &dom);
        let live = live_in(function);
        let phis = place_phis(vars, &promoted, &def_blocks, &df, &live, blocks);
        let mut entry = vec![vec![None; vars]; blocks];
        let mut exit = vec![vec![None; vars]; blocks];
        {
            let mut renamer = Renamer {
                function,
                phis: &phis,
                children: &children,
                promoted: &promoted,
                defs: &mut defs,
                def_vars: &mut def_vars,
                entry: &mut entry,
                exit: &mut exit,
                visited: vec![false; blocks],
            };
            let roots: Vec<usize> = if function.entry.index() < blocks {
                std::iter::once(function.entry.index())
                    .chain((0..blocks).filter(|b| *b != function.entry.index()))
                    .collect()
            } else {
                (0..blocks).collect()
            };
            for root in roots {
                if renamer.visited.get(root).copied() == Some(true) {
                    continue;
                }
                let mut current = params.clone();
                renamer.rename_block(root, &mut current);
            }
        }
        Self {
            promoted,
            storage,
            phis,
            preds,
            entry,
            defs,
            def_vars,
            exit,
        }
    }

    pub fn def_name(&self, block: usize, position: usize) -> Option<&str> {
        self.defs
            .get(block)
            .and_then(|row| row.get(position))
            .and_then(Option::as_deref)
    }

    pub fn use_name(&self, block: usize, position: usize, var: usize) -> Option<&str> {
        let row = self.defs.get(block)?;
        let vars = self.def_vars.get(block)?;
        for index in (0..position).rev() {
            if vars.get(index).copied().flatten() == Some(var)
                && let Some(name) = row.get(index).and_then(Option::as_deref)
            {
                return Some(name);
            }
        }
        self.entry
            .get(block)
            .and_then(|values| values.get(var))
            .and_then(Option::as_deref)
    }
}

fn place_phis(
    vars: usize,
    promoted: &[bool],
    def_blocks: &[BTreeSet<usize>],
    frontiers: &[BTreeSet<usize>],
    live: &[Vec<bool>],
    blocks: usize,
) -> Vec<Vec<Phi>> {
    let mut phis: Vec<Vec<Phi>> = vec![Vec::new(); blocks];
    for var in 0..vars {
        if !promoted[var] {
            continue;
        }
        let mut defining = def_blocks[var].clone();
        let mut work: Vec<usize> = defining.iter().copied().collect();
        while let Some(block) = work.pop() {
            let Some(targets) = frontiers.get(block) else {
                continue;
            };
            for &target in targets {
                let live_here = live
                    .get(target)
                    .and_then(|row| row.get(var))
                    .copied()
                    .unwrap_or(false);
                if !live_here {
                    continue;
                }
                let exists = phis
                    .get(target)
                    .is_some_and(|list| list.iter().any(|phi| phi.var == var));
                if exists {
                    continue;
                }
                if let Some(list) = phis.get_mut(target) {
                    list.push(Phi {
                        var,
                        name: format!("%phi{target}_{var}"),
                    });
                }
                if defining.insert(target) {
                    work.push(target);
                }
            }
        }
    }
    phis
}

struct Renamer<'a> {
    function: &'a MirFunction,
    phis: &'a [Vec<Phi>],
    children: &'a [Vec<usize>],
    promoted: &'a [bool],
    defs: &'a mut [Vec<Option<String>>],
    def_vars: &'a mut [Vec<Option<usize>>],
    entry: &'a mut [Vec<Option<String>>],
    exit: &'a mut [Vec<Option<String>>],
    visited: Vec<bool>,
}

impl Renamer<'_> {
    fn rename_block(&mut self, block: usize, current: &mut Vec<Option<String>>) {
        if block >= self.function.blocks.len() || self.visited.get(block).copied() != Some(false) {
            return;
        }
        if let Some(slot) = self.visited.get_mut(block) {
            *slot = true;
        }
        for phi in self.phis.get(block).map_or(&[][..], Vec::as_slice) {
            if let Some(slot) = current.get_mut(phi.var) {
                *slot = Some(phi.name.clone());
            }
        }
        if let Some(slot) = self.entry.get_mut(block) {
            slot.clone_from(current);
        }
        for (position, instr) in self.function.blocks[block].instrs.iter().enumerate() {
            let Some(var) = ssa_dest(instr) else {
                continue;
            };
            if var >= self.promoted.len() || !self.promoted[var] {
                continue;
            }
            let name = format!("%r{block}_{position}_{var}");
            if let Some(slot) = self
                .defs
                .get_mut(block)
                .and_then(|row| row.get_mut(position))
            {
                *slot = Some(name.clone());
            }
            if let Some(slot) = self
                .def_vars
                .get_mut(block)
                .and_then(|row| row.get_mut(position))
            {
                *slot = Some(var);
            }
            if let Some(slot) = current.get_mut(var) {
                *slot = Some(name);
            }
        }
        if let Some(slot) = self.exit.get_mut(block) {
            slot.clone_from(current);
        }
        let children: Vec<usize> = self
            .children
            .get(block)
            .map_or(&[][..], Vec::as_slice)
            .to_vec();
        for child in children {
            let mut next = current.clone();
            self.rename_block(child, &mut next);
        }
    }
}
