use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirFunction, MirInstr, MirSlot, MirTerminator, MirVRegInfo};
use bpc_typecheck::{IntKind, Ty};

pub fn int_vregs(count: usize) -> Vec<MirVRegInfo> {
    vec![
        MirVRegInfo {
            ty: Ty::Int(IntKind::I64),
            unique: false,
            disjoint: false
        };
        count
    ]
}

pub fn small_function(vregs: usize, instrs: Vec<MirInstr>, ret: MirVReg) -> MirFunction {
    let slot = MirSlot {
        bytes: 8,
        align: 8,
        unique: false,
        disjoint: false,
    };
    MirFunction {
        id: bpc_hir::FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: "small".to_owned(),
        params: Vec::new(),
        param_ranges: Vec::new(),
        param_min_lengths: Vec::new(),
        return_range: None,
        total: false,
        secret: false,
        algebra: bpc_hir::AlgebraMode::None,
        neuro_flags: bpc_hir::NeuroFlags::NONE,
        sret: None,
        return_type: Ty::Int(IntKind::I64),
        vregs: int_vregs(vregs),
        slots: vec![slot.clone(), slot],
        blocks: vec![MirBlock {
            instrs,
            terminator: Some(MirTerminator::Return(Some(ret))),
        }],
        entry: MirBlockId::new(0),
    }
}
