use crate::ir::{MirConst, MirInstr};
use crate::opt_egraph_core::ENode;
use bpc_parser::ast::{BinaryOp, UnaryOp};

pub fn op_latency(op: BinaryOp) -> u64 {
    match op {
        BinaryOp::Multiply => 3,
        BinaryOp::Divide | BinaryOp::Remainder => 20,
        BinaryOp::Add
        | BinaryOp::Subtract
        | BinaryOp::BitAnd
        | BinaryOp::BitOr
        | BinaryOp::BitXor
        | BinaryOp::ShiftLeft
        | BinaryOp::ShiftRight
        | BinaryOp::Equal
        | BinaryOp::NotEqual
        | BinaryOp::Less
        | BinaryOp::LessEqual
        | BinaryOp::Greater
        | BinaryOp::GreaterEqual
        | BinaryOp::LogicalAnd
        | BinaryOp::LogicalOr => 1,
    }
}

pub fn node_latency(node: ENode) -> u64 {
    match node {
        ENode::Leaf(_) | ENode::Const(_) => 0,
        ENode::Not(_) => 1,
        ENode::Bin(op, _, _) => op_latency(op),
    }
}

pub fn instr_latency(instr: &MirInstr) -> u64 {
    match instr {
        MirInstr::Const {
            value: MirConst::Int(_),
            ..
        }
        | MirInstr::Copy { .. } => 0,
        MirInstr::Unary { op, .. } => match op {
            UnaryOp::BitNot | UnaryOp::Not | UnaryOp::Negate => 1,
            UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => 0,
        },
        MirInstr::Binary { op, .. } => op_latency(*op),
        _ => 1,
    }
}

pub fn instrs_latency(instrs: &[MirInstr]) -> u64 {
    instrs.iter().fold(0_u64, |total, instr| {
        total.saturating_add(instr_latency(instr))
    })
}
