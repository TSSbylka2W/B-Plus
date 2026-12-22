use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirVRegInfo};
use crate::opt_memory_pack_addr::single_consts;
use crate::opt_string_cfg::{instr_uses, term_uses};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

const MAX_INSTRS: usize = 40_000;
const MAX_VREGS: usize = 8_000;
const MAX_REWRITES: usize = 8;

fn two_adic_inverse(odd: u64) -> u64 {
    let mut inverse = odd;
    for _ in 0..6 {
        inverse = inverse.wrapping_mul(2_u64.wrapping_sub(odd.wrapping_mul(inverse)));
    }
    inverse
}

struct Expanded {
    extra: Vec<MirVRegInfo>,
    instrs: Vec<MirInstr>,
}

struct Builder {
    base: usize,
    extra: Vec<MirVRegInfo>,
    instrs: Vec<MirInstr>,
}

impl Builder {
    fn new(base: usize) -> Self {
        Self {
            base,
            extra: Vec::new(),
            instrs: Vec::new(),
        }
    }

    fn reg(&mut self) -> MirVReg {
        let reg = MirVReg::new(self.base.saturating_add(self.extra.len()));
        self.extra.push(MirVRegInfo {
            ty: Ty::Int(IntKind::I64),
            unique: false,
            disjoint: false,
        });
        reg
    }

    fn constant(&mut self, value: u64) -> MirVReg {
        let dest = self.reg();
        self.instrs.push(MirInstr::Const {
            dest,
            value: MirConst::Int(value),
        });
        dest
    }

    fn binary(&mut self, op: BinaryOp, left: MirVReg, right: MirVReg) -> MirVReg {
        let dest = self.reg();
        self.instrs.push(MirInstr::Binary {
            dest,
            op,
            left,
            right,
        });
        dest
    }
}

fn used_once(counts: &[u32], reg: MirVReg) -> bool {
    counts.get(reg.index()).copied() == Some(1)
}

fn const_zero(consts: &HashMap<MirVReg, i64>, reg: MirVReg) -> bool {
    consts.get(&reg).copied() == Some(0)
}

fn compare_candidate(
    instr: &MirInstr,
    remainders: &HashMap<MirVReg, (MirVReg, u64)>,
    consts: &HashMap<MirVReg, i64>,
    counts: &[u32],
) -> Option<(MirVReg, MirVReg, u64, bool)> {
    let MirInstr::Binary {
        dest,
        op: op @ (BinaryOp::Equal | BinaryOp::NotEqual),
        left,
        right,
    } = instr
    else {
        return None;
    };
    let remainder = if const_zero(consts, *right) {
        *left
    } else if const_zero(consts, *left) {
        *right
    } else {
        return None;
    };
    if !used_once(counts, remainder) {
        return None;
    }
    let (source, divisor) = remainders.get(&remainder).copied()?;
    Some((*dest, source, divisor, *op == BinaryOp::Equal))
}

fn expand(source: MirVReg, dest: MirVReg, divisor: u64, positive: bool, base: usize) -> Expanded {
    let mut builder = Builder::new(base);
    let shift = builder.constant(63);
    let sign = builder.binary(BinaryOp::ShiftRight, source, shift);
    let xored = builder.binary(BinaryOp::BitXor, source, sign);
    let magnitude = builder.binary(BinaryOp::Subtract, xored, sign);
    let inverse = builder.constant(two_adic_inverse(divisor));
    let product = builder.binary(BinaryOp::Multiply, magnitude, inverse);
    let signbit = builder.constant(1_u64 << 63);
    let limit = builder.constant(u64::MAX / divisor);
    let left = builder.binary(BinaryOp::BitXor, product, signbit);
    let right = builder.binary(BinaryOp::BitXor, limit, signbit);
    let op = if positive {
        BinaryOp::LessEqual
    } else {
        BinaryOp::Greater
    };
    builder.instrs.push(MirInstr::Binary {
        dest,
        op,
        left,
        right,
    });
    Expanded {
        extra: builder.extra,
        instrs: builder.instrs,
    }
}

fn use_counts(function: &MirFunction) -> Vec<u32> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            for reg in instr_uses(instr) {
                if let Some(slot) = counts.get_mut(reg.index()) {
                    *slot = slot.saturating_add(1);
                }
            }
        }
        for reg in term_uses(block.terminator.as_ref()) {
            if let Some(slot) = counts.get_mut(reg.index()) {
                *slot = slot.saturating_add(1);
            }
        }
    }
    counts
}

pub fn reduce_hensel_divisibility(function: &mut MirFunction) -> bool {
    let instr_count: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if instr_count > MAX_INSTRS || function.vregs.len() > MAX_VREGS {
        return false;
    }
    let consts = single_consts(function);
    let counts = use_counts(function);
    let base = function.vregs.len();
    let mut extra = Vec::new();
    let mut rewrites = 0_usize;
    for block in &mut function.blocks {
        let mut remainders: HashMap<MirVReg, (MirVReg, u64)> = HashMap::new();
        let mut replacements: HashMap<usize, Expanded> = HashMap::new();
        for (index, instr) in block.instrs.iter().enumerate() {
            if rewrites < MAX_REWRITES
                && let Some((dest, source, divisor, positive)) =
                    compare_candidate(instr, &remainders, &consts, &counts)
            {
                replacements.insert(
                    index,
                    expand(
                        source,
                        dest,
                        divisor,
                        positive,
                        base.saturating_add(extra.len()),
                    ),
                );
                rewrites = rewrites.saturating_add(1);
            }
            if let MirInstr::Binary {
                dest,
                op: BinaryOp::Remainder,
                left,
                right,
            } = instr
                && let Some(raw) = consts.get(right).copied()
            {
                let divisor = raw.cast_unsigned();
                if divisor > 1 && divisor & 1 == 1 {
                    remainders.insert(*dest, (*left, divisor));
                }
            }
        }
        if replacements.is_empty() {
            continue;
        }
        let old = std::mem::take(&mut block.instrs);
        let mut kept = Vec::with_capacity(old.len());
        for (index, instr) in old.into_iter().enumerate() {
            if let Some(expanded) = replacements.remove(&index) {
                extra.extend(expanded.extra);
                kept.extend(expanded.instrs);
            } else {
                kept.push(instr);
            }
        }
        block.instrs = kept;
    }
    function.vregs.extend(extra);
    rewrites > 0
}
