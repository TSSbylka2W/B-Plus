use crate::verify_clobber::{
    ClobberAbi, ClobberMask, verify_clobbers_with_allocation, verify_function_clobbers,
    verify_program_clobbers,
};
use crate::x64::Reg;
use bpc_mir::{
    MirBlock, MirBlockId, MirConst, MirFunction, MirInstr, MirProgram, MirTerminator, MirVReg,
    MirVRegInfo,
};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

fn int_vregs(count: usize) -> Vec<MirVRegInfo> {
    vec![MirVRegInfo::plain(Ty::Int(IntKind::I64)); count]
}

fn function_from(
    name: &str,
    vregs: usize,
    instrs: Vec<MirInstr>,
    ret: Option<MirVReg>,
) -> MirFunction {
    MirFunction {
        id: bpc_hir::FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: name.to_owned(),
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
        slots: Vec::new(),
        blocks: vec![MirBlock {
            instrs,
            terminator: Some(MirTerminator::Return(ret)),
        }],
        entry: MirBlockId::new(0),
    }
}

fn binary_function(op: BinaryOp) -> MirFunction {
    let instrs = vec![
        MirInstr::Const {
            dest: MirVReg::new(0),
            value: MirConst::Int(8),
        },
        MirInstr::Const {
            dest: MirVReg::new(1),
            value: MirConst::Int(2),
        },
        MirInstr::Binary {
            dest: MirVReg::new(2),
            op,
            left: MirVReg::new(0),
            right: MirVReg::new(1),
        },
    ];
    function_from("binary", 3, instrs, Some(MirVReg::new(2)))
}

fn call_function() -> MirFunction {
    let instrs = vec![
        MirInstr::Const {
            dest: MirVReg::new(1),
            value: MirConst::Int(7),
        },
        MirInstr::FuncAddr {
            dest: MirVReg::new(0),
            function: bpc_hir::FunctionId::new(0),
        },
        MirInstr::Call {
            dest: Some(MirVReg::new(2)),
            callee: MirVReg::new(0),
            args: vec![MirVReg::new(1)],
            sret: None,
        },
    ];
    function_from("caller", 3, instrs, Some(MirVReg::new(2)))
}

#[test]
fn clobber_mask_sets_and_unions_words() {
    let mask = ClobberMask::from_registers(&[Reg::Rax, Reg::Rdx, Reg::R15]);
    assert!(mask.contains(Reg::Rax));
    assert!(mask.contains(Reg::Rdx));
    assert!(mask.contains(Reg::R15));
    assert!(!mask.contains(Reg::Rcx));
    assert_eq!(mask.words()[0].count_ones(), 3);
    let combined = mask.union(ClobberMask::from_registers(&[Reg::Rcx]));
    assert!(combined.contains(Reg::Rcx));
    assert!(combined.contains(Reg::Rax));
    assert_eq!(combined.words()[0].count_ones(), 4);
    let mut manual = ClobberMask::empty();
    manual.insert(Reg::R8);
    assert!(manual.contains(Reg::R8));
}

#[test]
fn allocated_functions_respect_call_and_divide_clobbers() {
    let plain = verify_function_clobbers(&binary_function(BinaryOp::Add), ClobberAbi::Win64);
    assert!(plain.passed());
    assert_eq!(plain.checked, 0);
    for op in [
        BinaryOp::Divide,
        BinaryOp::Remainder,
        BinaryOp::ShiftLeft,
        BinaryOp::ShiftRight,
    ] {
        let function = binary_function(op);
        let report = verify_function_clobbers(&function, ClobberAbi::Win64);
        assert!(report.passed(), "unexpected hazards for {op:?}: {report:?}");
        assert!(report.checked > 0);
    }
    let caller = call_function();
    let report = verify_function_clobbers(&caller, ClobberAbi::Win64);
    assert!(report.passed(), "unexpected call hazards: {report:?}");
    assert!(report.checked > 0);
    let sysv = verify_function_clobbers(&caller, ClobberAbi::SysV);
    assert!(sysv.passed());
}

#[test]
fn fabricated_allocation_reports_live_across_clobber() {
    let divide = binary_function(BinaryOp::Divide);
    let regs = vec![Some(Reg::Rdx); 3];
    let report = verify_clobbers_with_allocation(&divide, &regs, ClobberAbi::Win64);
    assert!(!report.passed());
    assert!(report.findings.iter().any(|finding| {
        finding.code == "V2-CLOBBER" && finding.register == "rdx" && finding.position == 2
    }));

    let caller = call_function();
    let call_regs = vec![Some(Reg::Rbx), Some(Reg::Rbx), Some(Reg::R8)];
    let call_report = verify_clobbers_with_allocation(&caller, &call_regs, ClobberAbi::Win64);
    assert!(call_report.findings.iter().any(|finding| {
        finding.code == "V2-CLOBBER" && finding.register == "r8" && finding.position == 2
    }));
}

#[test]
fn program_clobber_report_merges_functions() {
    let program = MirProgram {
        globals: Vec::new(),
        functions: vec![binary_function(BinaryOp::Divide), call_function()],
        builtins: Vec::new(),
    };
    let report = verify_program_clobbers(&program, ClobberAbi::host());
    assert!(report.passed());
    assert!(report.checked >= 2);
}
