use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_string_cfg::new_vreg;
use crate::opt_whole_sites::terminator_remap;
use std::collections::HashMap;

pub fn variant_name(callee: &MirFunction, signature: &[Option<u64>]) -> String {
    let parts: Vec<String> = signature
        .iter()
        .map(|value| {
            value
                .as_ref()
                .map_or_else(|| "var".to_owned(), |bits| format!("{bits:016x}"))
        })
        .collect();
    format!(
        "{}__spec_{}_{}",
        callee.name,
        callee.id.index(),
        parts.join("_")
    )
}

pub fn build_variant(
    callee: &MirFunction,
    id: bpc_hir::FunctionId,
    name: String,
    signature: &[Option<u64>],
) -> Option<MirFunction> {
    let mut clone = callee.clone();
    clone.id = id;
    clone.name = name;
    let mut map: HashMap<MirVReg, MirVReg> = HashMap::new();
    let mut constants: Vec<MirInstr> = Vec::new();
    for (index, value) in signature.iter().enumerate() {
        let Some(bits) = *value else {
            continue;
        };
        let param = *clone.params.get(index)?;
        let ty = clone.vregs.get(param.index())?.ty.clone();
        let dest = new_vreg(&mut clone, ty);
        map.insert(param, dest);
        constants.push(MirInstr::Const {
            dest,
            value: MirConst::Int(bits),
        });
    }
    if map.is_empty() {
        return Some(clone);
    }
    replace_uses(&mut clone, &map);
    let entry = clone.entry.index();
    let block = clone.blocks.get_mut(entry)?;
    constants.extend(std::mem::take(&mut block.instrs));
    block.instrs = constants;
    Some(clone)
}

fn replace_uses(function: &mut MirFunction, map: &HashMap<MirVReg, MirVReg>) {
    for block in &mut function.blocks {
        for instr in &mut block.instrs {
            *instr = crate::opt_inline_remap::remap_instr(instr, map, 0);
        }
        if let Some(terminator) = block.terminator.as_ref() {
            block.terminator = Some(terminator_remap(terminator, map));
        }
    }
}
