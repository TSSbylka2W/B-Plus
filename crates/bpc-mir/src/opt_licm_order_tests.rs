use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_licm::hoist_invariants;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

fn reg(index: usize) -> MirVReg {
    MirVReg::new(index)
}

fn loop_function() -> MirFunction {
    let blocks = vec![
        MirBlock {
            instrs: Vec::new(),
            terminator: Some(MirTerminator::Goto(MirBlockId::new(2))),
        },
        MirBlock {
            instrs: vec![MirInstr::Binary {
                dest: reg(3),
                op: BinaryOp::Add,
                left: reg(2),
                right: reg(0),
            }],
            terminator: Some(MirTerminator::Goto(MirBlockId::new(2))),
        },
        MirBlock {
            instrs: vec![MirInstr::Const {
                dest: reg(2),
                value: MirConst::Int(7),
            }],
            terminator: Some(MirTerminator::Goto(MirBlockId::new(1))),
        },
    ];
    MirFunction {
        id: bpc_hir::FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: "loop_order".to_owned(),
        params: vec![reg(0)],
        param_ranges: Vec::new(),
        param_min_lengths: Vec::new(),
        return_range: None,
        total: false,
        secret: false,
        algebra: bpc_hir::AlgebraMode::None,
        neuro_flags: bpc_hir::NeuroFlags::NONE,
        sret: None,
        return_type: Ty::Int(IntKind::I64),
        vregs: vec![
            MirVRegInfo::plain(Ty::Int(IntKind::I64)),
            MirVRegInfo::plain(Ty::Int(IntKind::I64)),
            MirVRegInfo::plain(Ty::Int(IntKind::I64)),
            MirVRegInfo::plain(Ty::Int(IntKind::I64)),
        ],
        slots: Vec::new(),
        blocks,
        entry: MirBlockId::new(0),
    }
}

#[test]
fn hoists_invariants_in_dependency_order() {
    let mut function = loop_function();
    hoist_invariants(&mut function);
    let preheader = function.blocks.first().expect("preheader");
    let const_pos = preheader
        .instrs
        .iter()
        .position(|instr| matches!(instr, MirInstr::Const { dest, .. } if *dest == reg(2)));
    let binary_pos = preheader
        .instrs
        .iter()
        .position(|instr| matches!(instr, MirInstr::Binary { dest, .. } if *dest == reg(3)));
    assert!(const_pos.is_some(), "constant must be hoisted");
    assert!(binary_pos.is_some(), "dependent add must be hoisted");
    assert!(const_pos < binary_pos, "operand must precede dependent use");
}
