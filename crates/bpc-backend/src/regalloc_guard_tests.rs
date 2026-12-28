use crate::regalloc::allocate;
use crate::regalloc_guard::{check_allocation, sanitize};
use crate::regalloc_scan::scan;
use crate::x64::Reg;
use bpc_mir::{
    MirBlock, MirBlockId, MirConst, MirFunction, MirInstr, MirTerminator, MirVReg, MirVRegInfo,
};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

fn divided_function() -> MirFunction {
    let vregs = vec![MirVRegInfo::plain(Ty::Int(IntKind::I64)); 5];
    let instrs = vec![
        MirInstr::Const {
            dest: MirVReg::new(0),
            value: MirConst::Int(100),
        },
        MirInstr::Const {
            dest: MirVReg::new(1),
            value: MirConst::Int(3),
        },
        MirInstr::Const {
            dest: MirVReg::new(2),
            value: MirConst::Int(7),
        },
        MirInstr::Binary {
            dest: MirVReg::new(3),
            op: BinaryOp::Divide,
            left: MirVReg::new(0),
            right: MirVReg::new(1),
        },
        MirInstr::Binary {
            dest: MirVReg::new(4),
            op: BinaryOp::Add,
            left: MirVReg::new(2),
            right: MirVReg::new(3),
        },
    ];
    MirFunction {
        id: bpc_hir::FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: "divided".to_owned(),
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
        vregs,
        slots: Vec::new(),
        blocks: vec![MirBlock {
            instrs,
            terminator: Some(MirTerminator::Return(Some(MirVReg::new(4)))),
        }],
        entry: MirBlockId::new(0),
    }
}

#[test]
fn allocator_avoids_clobbered_registers() {
    let function = divided_function();
    let allocation = allocate(&function, true);
    let scan = scan(&function);
    let report = check_allocation(&function, &scan, &allocation.regs);
    assert!(report.is_clean());
    assert!(!allocation.regs.contains(&Some(Reg::Rdx)));
}

#[test]
fn guard_detects_and_clears_live_rdx_across_division() {
    let function = divided_function();
    let scan = scan(&function);
    let mut regs = vec![None; function.vregs.len()];
    regs[2] = Some(Reg::Rdx);
    let report = check_allocation(&function, &scan, &regs);
    assert!(!report.is_clean());
    assert!(
        report
            .violations
            .iter()
            .any(|item| item.vreg == 2 && item.reg == Reg::Rdx && item.position == 3)
    );
    let sanitized = sanitize(&function, &scan, &mut regs);
    assert!(!sanitized.is_clean());
    assert_eq!(regs[2], None);
    assert!(check_allocation(&function, &scan, &regs).is_clean());
}

#[test]
fn guard_ignores_non_crossing_use_of_caller_saved_register() {
    let function = divided_function();
    let scan = scan(&function);
    let mut regs = vec![None; function.vregs.len()];
    regs[1] = Some(Reg::Rdx);
    regs[3] = Some(Reg::R8);
    assert!(check_allocation(&function, &scan, &regs).is_clean());
}
