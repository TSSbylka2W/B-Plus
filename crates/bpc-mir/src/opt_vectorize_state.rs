use crate::ids::{MirSlotId, MirVReg};
use crate::ir::MirInstr;
use crate::opt_memory_pack_addr::AddrInfo;
use crate::opt_stream_fusion_ops::ValueFacts;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::IntKind;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct LoopShape {
    pub preheader: usize,
    pub header: usize,
    pub body: usize,
    pub index: MirVReg,
    pub bound: MirVReg,
    pub inclusive: bool,
    pub compare_pos: usize,
    pub stride_pos: usize,
}

#[derive(Clone, Debug)]
pub struct HeaderPlan {
    pub map: HashMap<MirVReg, MirVReg>,
    pub defined: HashSet<MirVReg>,
    pub mapped_bound: MirVReg,
}

#[derive(Clone, Copy, Debug)]
pub struct IndexedAddr {
    pub base: MirVReg,
    pub scale: u32,
    pub used: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct VecVal {
    pub slot: MirSlotId,
    pub kind: IntKind,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SplatKey {
    Const(u64, IntKind),
    Reg(MirVReg, IntKind),
}

#[derive(Clone, Copy, Debug)]
pub struct Reduction {
    pub acc: MirVReg,
    pub op: BinaryOp,
    pub fold_op: BinaryOp,
    pub kind: IntKind,
    pub acc_slot: MirSlotId,
}

#[derive(Default)]
pub struct MemoryEffects {
    pub slot_writes: HashSet<MirSlotId>,
    pub pointer_write: bool,
}

pub struct BodyState {
    pub kind: Option<IntKind>,
    pub mapped: HashMap<MirVReg, MirVReg>,
    pub vecs: HashMap<MirVReg, VecVal>,
    pub indexed: HashMap<MirVReg, IndexedAddr>,
    pub splats: HashMap<SplatKey, MirSlotId>,
    pub body_defs: HashSet<MirVReg>,
    pub reductions: Vec<Reduction>,
    pub reduction_positions: HashMap<usize, usize>,
    pub access_count: usize,
    pub preheader: Vec<MirInstr>,
    pub vector_body: Vec<MirInstr>,
}

impl BodyState {
    pub fn new(body_defs: HashSet<MirVReg>) -> Self {
        Self {
            kind: None,
            mapped: HashMap::new(),
            vecs: HashMap::new(),
            indexed: HashMap::new(),
            splats: HashMap::new(),
            body_defs,
            reductions: Vec::new(),
            reduction_positions: HashMap::new(),
            access_count: 0,
            preheader: Vec::new(),
            vector_body: Vec::new(),
        }
    }
}

pub struct BodyCtx<'a> {
    pub facts: &'a ValueFacts,
    pub header_map: &'a HashMap<MirVReg, MirVReg>,
    pub header_defined: &'a HashSet<MirVReg>,
    pub addrinfo: &'a AddrInfo,
    pub effects: &'a MemoryEffects,
    pub shape: &'a LoopShape,
}
