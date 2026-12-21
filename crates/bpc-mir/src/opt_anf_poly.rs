use crate::ids::MirVReg;
use crate::ir::MirInstr;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;
use std::collections::{BTreeSet, HashMap};

pub const MAX_CHAIN: usize = 24;
pub const MAX_TERMS: usize = 16;
const MAX_DEGREE: usize = 8;
const MAX_PAIRS: usize = 128;

pub type Mono = BTreeSet<MirVReg>;
pub type Poly = BTreeSet<Mono>;

#[derive(Clone, Copy)]
pub enum PureOp {
    And,
    Or,
    Xor,
    Not,
}

#[derive(Clone, Copy)]
pub struct PureNode {
    pub op: PureOp,
    pub left: MirVReg,
    pub right: MirVReg,
}

pub fn pure_node(instr: &MirInstr, types: &[Ty]) -> Option<(MirVReg, PureNode)> {
    let (dest, op, left, right) = match instr {
        MirInstr::Binary {
            dest,
            op: BinaryOp::BitAnd,
            left,
            right,
        } => (*dest, PureOp::And, *left, *right),
        MirInstr::Binary {
            dest,
            op: BinaryOp::BitOr,
            left,
            right,
        } => (*dest, PureOp::Or, *left, *right),
        MirInstr::Binary {
            dest,
            op: BinaryOp::BitXor,
            left,
            right,
        } => (*dest, PureOp::Xor, *left, *right),
        MirInstr::Unary {
            dest,
            op: UnaryOp::BitNot,
            operand,
        } => (*dest, PureOp::Not, *operand, *operand),
        _ => return None,
    };
    let ty = types.get(dest.index())?;
    let Ty::Int(kind) = ty else {
        return None;
    };
    if kind.bits() != 64 || types.get(left.index()) != Some(ty) {
        return None;
    }
    if !matches!(op, PureOp::Not) && types.get(right.index()) != Some(ty) {
        return None;
    }
    Some((dest, PureNode { op, left, right }))
}

fn singleton(reg: MirVReg) -> Poly {
    let mut mono = Mono::new();
    mono.insert(reg);
    let mut poly = Poly::new();
    poly.insert(mono);
    poly
}

fn xor_assign(target: &mut Poly, other: Poly) {
    for mono in other {
        if !target.remove(&mono) {
            target.insert(mono);
        }
    }
}

fn mul_poly(left: &Poly, right: &Poly) -> Option<Poly> {
    if left.len().saturating_mul(right.len()) > MAX_PAIRS {
        return None;
    }
    let mut result = Poly::new();
    for first in left {
        for second in right {
            let mut mono = first.clone();
            for reg in second {
                mono.insert(*reg);
            }
            if mono.len() > MAX_DEGREE {
                return None;
            }
            if !result.remove(&mono) {
                result.insert(mono);
            }
            if result.len() > MAX_TERMS {
                return None;
            }
        }
    }
    Some(result)
}

fn or_poly(left: &Poly, right: &Poly) -> Option<Poly> {
    let both = mul_poly(left, right)?;
    let mut result = left.clone();
    xor_assign(&mut result, right.clone());
    xor_assign(&mut result, both);
    (result.len() <= MAX_TERMS).then_some(result)
}

pub struct Parser<'a> {
    pub pure: &'a HashMap<usize, (MirVReg, PureNode)>,
    pub def_pos: &'a HashMap<MirVReg, Option<usize>>,
    pub def_counts: &'a HashMap<MirVReg, usize>,
    pub use_counts: &'a HashMap<MirVReg, usize>,
    pub removed: &'a [bool],
    pub internals: Vec<usize>,
}

impl Parser<'_> {
    fn operand(&mut self, reg: MirVReg, limit: usize, depth: usize) -> Option<Poly> {
        if depth > MAX_CHAIN || self.internals.len() >= MAX_CHAIN {
            return None;
        }
        let internal = self
            .def_pos
            .get(&reg)
            .copied()
            .flatten()
            .filter(|pos| *pos < limit)
            .filter(|pos| self.removed.get(*pos).is_some_and(|removed| !*removed))
            .filter(|pos| self.pure.contains_key(pos))
            .filter(|_| self.def_counts.get(&reg).copied() == Some(1))
            .filter(|_| self.use_counts.get(&reg).copied() == Some(1));
        let Some(pos) = internal else {
            return Some(singleton(reg));
        };
        self.internals.push(pos);
        self.node(pos, depth + 1)
    }

    pub fn node(&mut self, pos: usize, depth: usize) -> Option<Poly> {
        let (_, node) = self.pure.get(&pos)?;
        match node.op {
            PureOp::Not => {
                let mut poly = self.operand(node.left, pos, depth)?;
                xor_assign(&mut poly, Poly::from([Mono::new()]));
                Some(poly)
            }
            PureOp::Xor => {
                let left = self.operand(node.left, pos, depth)?;
                let mut right = self.operand(node.right, pos, depth)?;
                xor_assign(&mut right, left);
                (right.len() <= MAX_TERMS).then_some(right)
            }
            PureOp::And => {
                let left = self.operand(node.left, pos, depth)?;
                let right = self.operand(node.right, pos, depth)?;
                mul_poly(&left, &right)
            }
            PureOp::Or => {
                let left = self.operand(node.left, pos, depth)?;
                let right = self.operand(node.right, pos, depth)?;
                or_poly(&left, &right)
            }
        }
    }
}
