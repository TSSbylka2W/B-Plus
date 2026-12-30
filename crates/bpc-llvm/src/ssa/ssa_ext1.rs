use super::{Renamer, ssa_dest};
impl Renamer<'_> {
    pub(crate) fn rename_block(&mut self, block: usize, current: &mut Vec<Option<String>>) {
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
