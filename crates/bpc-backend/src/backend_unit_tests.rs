use crate::regalloc::allocate;
use crate::x64::{Assembler, Mem, Reg, Shift};
use bpc_mir::{
    MirBlock, MirBlockId, MirConst, MirFunction, MirInstr, MirTerminator, MirVReg, MirVRegInfo,
};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

#[test]
fn encodes_rep_stosb() {
    let mut asm = Assembler::new();
    asm.rep_stosb();
    let code = asm.finish();
    assert_eq!(code.bytes, vec![0xF3, 0xAA]);
}

#[test]
fn encodes_imul_and_shift_immediates() {
    let mut asm = Assembler::new();
    asm.imul(Reg::Rax, Reg::Rcx);
    asm.imul(Reg::R9, Reg::R10);
    asm.shift_imm8(Shift::Left, Reg::Rdx, 3);
    asm.shift_imm8(Shift::RightArithmetic, Reg::R8, 5);
    let code = asm.finish();
    assert_eq!(
        code.bytes,
        vec![
            0x48, 0x0F, 0xAF, 0xC1, 0x4D, 0x0F, 0xAF, 0xCA, 0x48, 0xC1, 0xE2, 0x03, 0x49, 0xC1,
            0xF8, 0x05
        ]
    );
}

#[test]
fn encodes_scaled_lea_and_rip_relative_load() {
    let mut asm = Assembler::new();
    asm.lea(Reg::Rax, Mem::with_scaled_index(Reg::Rax, Reg::Rax, 0, 8));
    let label = asm.label();
    asm.mov_reg_mem(Reg::R10, Mem::rip(label, 4));
    asm.bind(label);
    asm.data(&[0xAA]);
    let code = asm.finish();
    assert_eq!(
        code.bytes,
        vec![
            0x48, 0x8D, 0x84, 0xC0, 0, 0, 0, 0, 0x4C, 0x8B, 0x15, 4, 0, 0, 0, 0xAA
        ]
    );
}

#[test]
fn aligns_function_code_with_nops() {
    let mut asm = Assembler::new();
    asm.data(&[1, 2, 3]);
    asm.align_code();
    assert_eq!(asm.len(), 16);
    asm.align_code();
    assert_eq!(asm.len(), 16);
    asm.data(&[9]);
    asm.align_code();
    assert_eq!(asm.len(), 32);
    let code = asm.finish();
    assert!(code.bytes[3..16].iter().all(|byte| *byte == 0x90));
    assert_eq!(code.bytes.get(16).copied(), Some(9));
}

fn small_function(op: BinaryOp) -> MirFunction {
    let vregs = vec![
        MirVRegInfo {
            ty: Ty::Int(IntKind::I64)
        };
        3
    ];
    let instrs = vec![
        MirInstr::Const {
            dest: MirVReg::new(0),
            value: MirConst::Int(6),
        },
        MirInstr::Const {
            dest: MirVReg::new(1),
            value: MirConst::Int(3),
        },
        MirInstr::Binary {
            dest: MirVReg::new(2),
            op,
            left: MirVReg::new(0),
            right: MirVReg::new(1),
        },
    ];
    MirFunction {
        id: bpc_hir::FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: "small".to_owned(),
        params: Vec::new(),
        sret: None,
        return_type: Ty::Int(IntKind::I64),
        vregs,
        slots: Vec::new(),
        blocks: vec![MirBlock {
            instrs,
            terminator: Some(MirTerminator::Return(Some(MirVReg::new(2)))),
        }],
        entry: MirBlockId::new(0),
    }
}

#[test]
fn allocates_rdx_when_safe_and_excludes_it_for_division() {
    let add = small_function(BinaryOp::Add);
    let safe = allocate(&add, true);
    assert!(safe.regs.contains(&Some(Reg::Rdx)));
    assert!(!safe.saved.contains(&Reg::Rdx));
    let divide = small_function(BinaryOp::Divide);
    let unsafe_rdx = allocate(&divide, true);
    assert!(!unsafe_rdx.regs.contains(&Some(Reg::Rdx)));
    let sysv = allocate(&add, false);
    assert!(!sysv.regs.contains(&Some(Reg::Rdx)));
    assert!(!sysv.regs.contains(&Some(Reg::R8)));
    assert!(!sysv.regs.contains(&Some(Reg::R9)));
}
