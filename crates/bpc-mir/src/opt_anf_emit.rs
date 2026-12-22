use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr, MirVRegInfo};
use crate::opt_anf_poly::{Mono, Poly};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

pub fn candidate_cost(poly: &Poly) -> usize {
    let constant = usize::from(poly.contains(&Mono::new()));
    let products: usize = poly
        .iter()
        .filter(|mono| mono.len() >= 2)
        .map(|mono| mono.len() - 1)
        .sum();
    let terms = poly.len().saturating_sub(1);
    constant.saturating_add(products).saturating_add(terms)
}

struct EmitBuilder<'a> {
    out: &'a mut Vec<MirInstr>,
    extra: &'a mut Vec<MirVRegInfo>,
    base: usize,
    ty: Ty,
}

impl EmitBuilder<'_> {
    fn reg(&mut self) -> MirVReg {
        let reg = MirVReg::new(self.base.saturating_add(self.extra.len()));
        self.extra.push(MirVRegInfo {
            ty: self.ty.clone(),
            unique: false,
            disjoint: false,
        });
        reg
    }

    fn constant(&mut self, value: u64) -> MirVReg {
        let dest = self.reg();
        self.out.push(MirInstr::Const {
            dest,
            value: MirConst::Int(value),
        });
        dest
    }

    fn binary(&mut self, dest: MirVReg, op: BinaryOp, left: MirVReg, right: MirVReg) {
        self.out.push(MirInstr::Binary {
            dest,
            op,
            left,
            right,
        });
    }
}

fn emit_monomial(builder: &mut EmitBuilder<'_>, mono: &Mono, direct: Option<MirVReg>) -> MirVReg {
    let regs: Vec<MirVReg> = mono.iter().copied().collect();
    let target = direct.unwrap_or_else(|| builder.reg());
    let Some((&first, rest)) = regs.split_first() else {
        return target;
    };
    let Some((&last, middle)) = rest.split_last() else {
        return target;
    };
    let mut accumulator = first;
    for &reg in middle {
        let dest = builder.reg();
        builder.binary(dest, BinaryOp::BitAnd, accumulator, reg);
        accumulator = dest;
    }
    builder.binary(target, BinaryOp::BitAnd, accumulator, last);
    target
}

fn emit_terms(builder: &mut EmitBuilder<'_>, mut terms: Vec<MirVReg>, dest: MirVReg) {
    let Some(last) = terms.pop() else {
        return;
    };
    let Some(first) = terms.first().copied() else {
        builder.out.push(MirInstr::Copy { dest, source: last });
        return;
    };
    let mut accumulator = first;
    for reg in terms.into_iter().skip(1) {
        let intermediate = builder.reg();
        builder.binary(intermediate, BinaryOp::BitXor, accumulator, reg);
        accumulator = intermediate;
    }
    builder.binary(dest, BinaryOp::BitXor, accumulator, last);
}

pub fn synthesize(
    poly: &Poly,
    dest: MirVReg,
    ty: Ty,
    extra: &mut Vec<MirVRegInfo>,
    base: usize,
) -> Vec<MirInstr> {
    let mut out = Vec::new();
    let mut builder = EmitBuilder {
        out: &mut out,
        extra,
        base,
        ty,
    };
    if poly.is_empty() {
        builder.out.push(MirInstr::Const {
            dest,
            value: MirConst::Int(0),
        });
        return out;
    }
    let has_constant = poly.contains(&Mono::new());
    if poly.len() == 1 && has_constant {
        builder.out.push(MirInstr::Const {
            dest,
            value: MirConst::Int(u64::MAX),
        });
        return out;
    }
    let ones = has_constant.then(|| builder.constant(u64::MAX));
    let mut terms = Vec::with_capacity(poly.len());
    for mono in poly {
        if mono.is_empty() {
            if let Some(reg) = ones {
                terms.push(reg);
            }
        } else if mono.len() == 1 {
            if let Some(reg) = mono.iter().next() {
                terms.push(*reg);
            }
        } else if poly.len() == 1 {
            emit_monomial(&mut builder, mono, Some(dest));
            return out;
        } else {
            let reg = emit_monomial(&mut builder, mono, None);
            terms.push(reg);
        }
    }
    if terms.len() == 1 {
        if let Some(source) = terms.first().copied() {
            builder.out.push(MirInstr::Copy { dest, source });
        }
        return out;
    }
    emit_terms(&mut builder, terms, dest);
    out
}
