use crate::ir::{MirFunction, MirInstr, MirProgram, MirTerminator};

pub fn shrink(function: &MirFunction, predicate: &impl Fn(&MirFunction) -> bool) -> MirFunction {
    let mut current = function.clone();
    let mut changed = true;
    while changed {
        changed = false;
        if let Some(next) = shrink_instruction(&current, predicate) {
            current = next;
            changed = true;
            continue;
        }
        if let Some(next) = shrink_block(&current, predicate) {
            current = next;
            changed = true;
        }
    }
    current
}

fn reproduces(candidate: &MirFunction, predicate: &impl Fn(&MirFunction) -> bool) -> bool {
    let program = MirProgram {
        globals: Vec::new(),
        functions: vec![candidate.clone()],
        builtins: Vec::new(),
    };
    if crate::verify_program(&program, "shrink.bplus").is_err() {
        return false;
    }
    predicate(candidate)
}

fn shrink_instruction(
    function: &MirFunction,
    predicate: &impl Fn(&MirFunction) -> bool,
) -> Option<MirFunction> {
    for block in 0..function.blocks.len() {
        for position in 0..function.blocks[block].instrs.len() {
            let mut candidate = function.clone();
            candidate.blocks[block].instrs.remove(position);
            if reproduces(&candidate, predicate) {
                return Some(candidate);
            }
            let Some(dest) = crate::opt::defined_vreg(&function.blocks[block].instrs[position])
            else {
                continue;
            };
            if let Some(next) = replace_with_copy(function, block, position, dest, predicate) {
                return Some(next);
            }
        }
    }
    None
}

fn replace_with_copy(
    function: &MirFunction,
    block: usize,
    position: usize,
    dest: crate::MirVReg,
    predicate: &impl Fn(&MirFunction) -> bool,
) -> Option<MirFunction> {
    let ty = &function.vregs.get(dest.index())?.ty;
    for source_index in 0..function.vregs.len() {
        let source = crate::MirVReg::new(source_index);
        if source == dest || &function.vregs[source_index].ty != ty {
            continue;
        }
        if matches!(
            function.blocks[block].instrs[position],
            MirInstr::Copy { source: existing, .. } if existing == source
        ) {
            continue;
        }
        let mut candidate = function.clone();
        candidate.blocks[block].instrs[position] = MirInstr::Copy { dest, source };
        if reproduces(&candidate, predicate) {
            return Some(candidate);
        }
    }
    None
}

fn shrink_block(
    function: &MirFunction,
    predicate: &impl Fn(&MirFunction) -> bool,
) -> Option<MirFunction> {
    for index in 0..function.blocks.len() {
        let successor = match function.blocks[index].terminator.as_ref() {
            Some(MirTerminator::Goto(target)) => *target,
            Some(MirTerminator::Branch { then_block, .. }) => *then_block,
            _ => continue,
        };
        if successor.index() == index || function.blocks[index].instrs.is_empty() {
            continue;
        }
        if matches!(
            function.blocks[index].terminator.as_ref(),
            Some(MirTerminator::Goto(target)) if *target == successor
        ) {
            continue;
        }
        let mut candidate = function.clone();
        candidate.blocks[index].instrs.clear();
        candidate.blocks[index].terminator = Some(MirTerminator::Goto(successor));
        if reproduces(&candidate, predicate) {
            return Some(candidate);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::shrink;
    use crate::ir::{MirConst, MirFunction, MirInstr};
    use crate::opt_fuzz_gen::generate_program;
    use crate::opt_fuzz_tests::execute;

    fn diverges(original: &MirFunction, candidate: &MirFunction) -> bool {
        [0_u64, 1, 3, 5, 6].iter().any(|input| {
            let before = execute(original, *input);
            let after = execute(candidate, *input);
            before != after
        })
    }

    fn instruction_count(function: &MirFunction) -> usize {
        function.blocks.iter().map(|block| block.instrs.len()).sum()
    }

    #[test]
    fn shrinker_minimizes_injected_divergence() {
        let original = generate_program(11);
        let mut broken = original.clone();
        let seed_constant = broken.functions[0].blocks[0]
            .instrs
            .iter_mut()
            .find_map(|instr| match instr {
                MirInstr::Const {
                    value: MirConst::Int(bits),
                    ..
                } if *bits < 17 => {
                    *bits = bits.wrapping_add(1);
                    Some(())
                }
                _ => None,
            });
        assert!(seed_constant.is_some());
        let source = original.functions[0].clone();
        let target = broken.functions[0].clone();
        assert!(diverges(&source, &target));
        let shrunk = shrink(&target, &|candidate| diverges(&source, candidate));
        assert!(diverges(&source, &shrunk));
        assert!(instruction_count(&shrunk) < instruction_count(&target));
    }
}
