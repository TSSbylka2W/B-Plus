use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt::defined_vreg;
use crate::opt_lattice::Fact;
use crate::opt_lattice_ops::{binary_fact, bool_fact, unary_fact};
use crate::opt_string_cfg::{collect_instr_uses, successors, term_uses};
use bpc_typecheck::{IntKind, Ty};

pub struct LiveInfo {
    pub live_list: Vec<Vec<MirVReg>>,
}

impl LiveInfo {
    pub fn build(function: &MirFunction) -> Self {
        let vars = function.vregs.len();
        let blocks = function.blocks.len();
        let words = vars.div_ceil(64);
        let mut use_sets = vec![vec![0_u64; words]; blocks];
        let mut def_sets = vec![vec![0_u64; words]; blocks];
        let succs = successors(function);
        let mut local = vec![0_u64; words];
        let mut uses = Vec::new();
        for (index, block) in function.blocks.iter().enumerate() {
            local.fill(0);
            for instr in &block.instrs {
                uses.clear();
                collect_instr_uses(instr, &mut uses);
                for &reg in &uses {
                    let var = reg.index();
                    if var < vars && !bit(&local, var) {
                        set_bit(&mut use_sets[index], var);
                    }
                }
                if let Some(dest) = defined_vreg(instr) {
                    let var = dest.index();
                    if var < vars {
                        set_bit(&mut local, var);
                        set_bit(&mut def_sets[index], var);
                    }
                }
            }
            for reg in term_uses(block.terminator.as_ref()) {
                let var = reg.index();
                if var < vars && !bit(&local, var) {
                    set_bit(&mut use_sets[index], var);
                }
            }
        }
        let mut live_in = vec![vec![0_u64; words]; blocks];
        let mut out = vec![0_u64; words];
        loop {
            let mut changed = false;
            for block in (0..blocks).rev() {
                out.fill(0);
                for &succ in &succs[block] {
                    if let Some(row) = live_in.get(succ) {
                        for (slot, value) in out.iter_mut().zip(row) {
                            *slot |= *value;
                        }
                    }
                }
                let row = &mut live_in[block];
                for (((slot, &use_word), &def_word), &out_word) in row
                    .iter_mut()
                    .zip(&use_sets[block])
                    .zip(&def_sets[block])
                    .zip(&out)
                {
                    let value = use_word | (out_word & !def_word);
                    if value != *slot {
                        *slot = value;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let live_list = live_in
            .iter()
            .map(|row| {
                let mut list = Vec::new();
                for (word, &word_bits) in row.iter().enumerate() {
                    let mut bits = word_bits;
                    while bits != 0 {
                        let offset = bits.trailing_zeros() as usize;
                        let index = word * 64 + offset;
                        if index < vars {
                            list.push(MirVReg::new(index));
                        }
                        bits &= bits - 1;
                    }
                }
                list
            })
            .collect();
        Self { live_list }
    }
}

fn bit(row: &[u64], index: usize) -> bool {
    row.get(index / 64)
        .is_some_and(|word| (word >> (index % 64)) & 1 != 0)
}

fn set_bit(row: &mut [u64], index: usize) {
    if let Some(word) = row.get_mut(index / 64) {
        *word |= 1_u64 << (index % 64);
    }
}

pub struct Scratch {
    values: Vec<Fact>,
    stamps: Vec<u32>,
    generation: u32,
}

impl Scratch {
    pub fn new(vars: usize) -> Self {
        Self {
            values: vec![Fact::top(); vars],
            stamps: vec![0; vars],
            generation: 0,
        }
    }

    pub fn load(&mut self, live_list: &[MirVReg], state: &[Fact]) {
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.stamps.fill(0);
            self.generation = 1;
        }
        for (&reg, &fact) in live_list.iter().zip(state) {
            if fact == Fact::top() {
                continue;
            }
            let index = reg.index();
            if let (Some(stamp), Some(value)) =
                (self.stamps.get_mut(index), self.values.get_mut(index))
            {
                *stamp = self.generation;
                *value = fact;
            }
        }
    }

    pub fn get(&self, reg: MirVReg) -> Fact {
        let index = reg.index();
        if self.stamps.get(index).copied() == Some(self.generation) {
            self.values.get(index).copied().unwrap_or_else(Fact::top)
        } else {
            Fact::top()
        }
    }

    pub fn set(&mut self, reg: MirVReg, fact: Fact) {
        let index = reg.index();
        if index >= self.stamps.len() {
            return;
        }
        if fact == Fact::top() {
            if self.stamps[index] == self.generation {
                self.values[index] = Fact::top();
            }
        } else {
            self.stamps[index] = self.generation;
            self.values[index] = fact;
        }
    }
}

pub fn transfer_instr(instr: &MirInstr, state: &mut Scratch, types: &[Ty]) {
    match instr {
        MirInstr::Const { dest, value } => {
            let fact = if types.get(dest.index()).is_some_and(supported_type) {
                match value {
                    MirConst::Int(bits) => Fact::constant_bits(*bits),
                    _ => Fact::top(),
                }
            } else {
                Fact::top()
            };
            state.set(*dest, fact);
        }
        MirInstr::Copy { dest, source } => {
            let fact = if types.get(dest.index()).is_some_and(supported_type) {
                state.get(*source)
            } else {
                Fact::top()
            };
            state.set(*dest, fact);
        }
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => {
            let fact = if types.get(dest.index()).is_some_and(supported_type) {
                binary_fact(*op, state.get(*left), state.get(*right), left == right)
            } else {
                Fact::top()
            };
            state.set(*dest, fact);
        }
        MirInstr::Unary { dest, op, operand } => {
            let fact = if types.get(dest.index()).is_some_and(supported_type) {
                unary_fact(*op, state.get(*operand))
            } else {
                Fact::top()
            };
            state.set(*dest, fact);
        }
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => {
            let fact = cast_fact(target, state, *operand);
            state.set(*dest, fact);
        }
        MirInstr::VectorCompare { dest, .. } => state.set(*dest, bool_fact()),
        MirInstr::ScanEq { dest, .. } => state.set(
            *dest,
            Fact::from_range(crate::opt_range::Range {
                lo: 0,
                hi: i64::from(u32::MAX),
            }),
        ),
        MirInstr::Select {
            dest,
            then_value,
            else_value,
            ..
        } => {
            let fact = state.get(*then_value).join(state.get(*else_value));
            state.set(*dest, fact);
        }
        MirInstr::Load { dest, ty, .. } => {
            let fact = if matches!(ty, Ty::Bool) {
                bool_fact()
            } else {
                Fact::top()
            };
            state.set(*dest, fact);
        }
        MirInstr::MulHigh { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::VectorBinary { dest, .. }
        | MirInstr::VectorSimd { dest, .. }
        | MirInstr::VectorUnary { dest, .. }
        | MirInstr::ShuffleLut { dest, .. } => state.set(*dest, Fact::top()),
        MirInstr::Call { dest, .. } => {
            if let Some(dest) = dest {
                state.set(*dest, Fact::top());
            }
        }
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => {}
    }
}

fn cast_fact(target: &Ty, state: &Scratch, operand: MirVReg) -> Fact {
    if matches!(target, Ty::Bool) {
        state
            .get(operand)
            .truth()
            .map_or_else(bool_fact, |value| Fact::constant_bits(u64::from(value)))
    } else {
        Fact::top()
    }
}

pub fn supported_type(ty: &Ty) -> bool {
    matches!(ty, Ty::Bool | Ty::Int(IntKind::I64 | IntKind::U64))
}
