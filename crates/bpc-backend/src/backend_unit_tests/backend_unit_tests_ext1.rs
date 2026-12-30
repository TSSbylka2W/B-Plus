use super::*;
#[test]
pub fn call_at_interval_start_blocks_scratch_and_caller_registers() {
    let dest = MirVReg::new(0);
    let callee = MirVReg::new(1);
    let function = MirFunction {
        id: bpc_hir::FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: "call_start".to_owned(),
        params: vec![callee],
        param_ranges: Vec::new(),
        param_min_lengths: Vec::new(),
        return_range: None,
        total: false,
        secret: false,
        algebra: bpc_hir::AlgebraMode::None,
        neuro_flags: bpc_hir::NeuroFlags::NONE,
        sret: None,
        return_type: Ty::Int(IntKind::I64),
        vregs: int_vregs(2),
        slots: Vec::new(),
        blocks: vec![MirBlock {
            instrs: vec![MirInstr::Call {
                dest: Some(dest),
                callee,
                args: Vec::new(),
                sret: None,
            }],
            terminator: Some(MirTerminator::Return(Some(dest))),
        }],
        entry: MirBlockId::new(0),
    };
    let allocation = allocate(&function, true);
    let register = allocation.regs[dest.index()].expect("call result register");
    assert!(matches!(
        register,
        Reg::Rbx | Reg::R12 | Reg::R13 | Reg::R14 | Reg::R15
    ));
}
