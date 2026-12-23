use crate::regalloc::allocate;
use crate::x64::{Assembler, Mem, Reg, Shift, VectorOp, Xmm};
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
fn encodes_float_vector_sse_and_avx_ops() {
    let mut asm = Assembler::new();
    asm.avx_pslld_imm(Xmm::X1, 31);
    asm.avx_psllq_imm(Xmm::X2, 63);
    asm.avx_vector_reg(VectorOp::FloatMultiply, 4, Xmm::X0, Xmm::X0, Xmm::X1);
    asm.avx_cmpps_reg(Xmm::X0, Xmm::X0, Xmm::X1);
    asm.cmpps_xmm(Xmm::X0, Xmm::X1);
    asm.cmppd_xmm(Xmm::X0, Xmm::X1);
    asm.movmskps_gp(Reg::Rax, Xmm::X0);
    asm.movmskpd_gp(Reg::Rax, Xmm::X0);
    asm.pslld_xmm(Xmm::X0, 31);
    let code = asm.finish();
    assert_eq!(
        code.bytes,
        vec![
            0xC4, 0xE1, 0x75, 0x72, 0xF1, 0x1F, 0xC4, 0xE1, 0x6D, 0x73, 0xF2, 0x3F, 0xC4, 0xE1,
            0x7C, 0x59, 0xC1, 0xC4, 0xE1, 0x7C, 0xC2, 0xC1, 0x00, 0x0F, 0xC2, 0xC1, 0x00, 0x66,
            0x0F, 0xC2, 0xC1, 0x00, 0x0F, 0x50, 0xC0, 0x66, 0x0F, 0x50, 0xC0, 0x66, 0x0F, 0x72,
            0xF0, 0x1F
        ]
    );
}
#[test]
fn encodes_avx2_vptest_and_vpshufb() {
    let mut asm = Assembler::new();
    asm.avx_vptest_reg(Xmm::X0, Xmm::X1);
    asm.avx_vpshufb_reg(Xmm::X0, Xmm::X1, Xmm::X2);
    let code = asm.finish();
    assert_eq!(
        code.bytes,
        vec![0xC4, 0xE2, 0x7D, 0x17, 0xC1, 0xC4, 0xE2, 0x75, 0x00, 0xC2]
    );
}
#[test]
fn encodes_avx2_ymm_scan_and_checksum_ops() {
    let mut asm = Assembler::new();
    asm.avx_vpbroadcastb_reg(Xmm::X0, Xmm::X0);
    asm.avx_pcmpeqb_reg(Xmm::X1, Xmm::X1, Xmm::X0);
    asm.avx_vpsadbw_reg(Xmm::X0, Xmm::X1, Xmm::X0);
    asm.avx_vextracti128_high(Xmm::X0, Xmm::X2);
    asm.paddq_xmm(Xmm::X2, Xmm::X0);
    asm.avx_vector_reg(VectorOp::Add, 8, Xmm::X2, Xmm::X2, Xmm::X0);
    let code = asm.finish();
    assert_eq!(
        code.bytes,
        vec![
            0xC4, 0xE2, 0x7D, 0x78, 0xC0, 0xC4, 0xE1, 0x75, 0x74, 0xC8, 0xC4, 0xE1, 0x75, 0xF6,
            0xC0, 0xC4, 0xE3, 0x7D, 0x39, 0xD0, 0x01, 0x66, 0x0F, 0xD4, 0xD0, 0xC4, 0xE1, 0x6D,
            0xD4, 0xD0
        ]
    );
}
#[test]
fn encodes_scanner_sse_and_avx_helpers() {
    let mut asm = Assembler::new();
    asm.avx_vpmovmskb_gp(Reg::Rax, Xmm::X1);
    asm.avx_vpmovmskb_gp(Reg::R11, Xmm::X1);
    asm.pshufb_xmm(Xmm::X0, Xmm::X1);
    asm.pmovmskb_gp(Reg::Rax, Xmm::X0);
    asm.movq_xmm(Xmm::X1, Reg::R11);
    asm.punpcklbw_xmm(Xmm::X1, Xmm::X1);
    asm.punpcklwd_xmm(Xmm::X1, Xmm::X1);
    asm.pshufd_xmm(Xmm::X1, Xmm::X1, 0);
    let code = asm.finish();
    assert_eq!(
        code.bytes,
        vec![
            0xC5, 0xFD, 0xD7, 0xC1, 0xC5, 0x7D, 0xD7, 0xD9, 0x66, 0x0F, 0x38, 0x00, 0xC1, 0x66,
            0x0F, 0xD7, 0xC0, 0x66, 0x49, 0x0F, 0x6E, 0xCB, 0x66, 0x0F, 0x60, 0xC9, 0x66, 0x0F,
            0x61, 0xC9, 0x66, 0x0F, 0x70, 0xC9, 0x00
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
    let vregs = vec![MirVRegInfo::plain(Ty::Int(IntKind::I64)); 3];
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

fn int_vregs(count: usize) -> Vec<MirVRegInfo> {
    vec![MirVRegInfo::plain(Ty::Int(IntKind::I64)); count]
}

#[test]
fn backward_edge_extends_live_range_before_header_use() {
    let v0 = MirVReg::new(0);
    let v1 = MirVReg::new(1);
    let v2 = MirVReg::new(2);
    let one = MirBlockId::new(1);
    let two = MirBlockId::new(2);
    let function = MirFunction {
        id: bpc_hir::FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: "loop_live".to_owned(),
        params: vec![v1],
        param_ranges: Vec::new(),
        param_min_lengths: Vec::new(),
        return_range: None,
        total: false,
        secret: false,
        algebra: bpc_hir::AlgebraMode::None,
        neuro_flags: bpc_hir::NeuroFlags::NONE,
        sret: None,
        return_type: Ty::Int(IntKind::I64),
        vregs: int_vregs(3),
        slots: Vec::new(),
        blocks: vec![
            MirBlock {
                instrs: vec![MirInstr::Const {
                    dest: v0,
                    value: MirConst::Int(1),
                }],
                terminator: Some(MirTerminator::Branch {
                    condition: v1,
                    then_block: one,
                    else_block: one,
                }),
            },
            MirBlock {
                instrs: Vec::new(),
                terminator: Some(MirTerminator::Branch {
                    condition: v2,
                    then_block: two,
                    else_block: two,
                }),
            },
            MirBlock {
                instrs: vec![MirInstr::Const {
                    dest: v2,
                    value: MirConst::Int(2),
                }],
                terminator: Some(MirTerminator::Goto(MirBlockId::new(0))),
            },
        ],
        entry: MirBlockId::new(0),
    };
    let allocation = allocate(&function, true);
    assert!(allocation.regs[v0.index()].is_some());
    assert!(allocation.regs[v2.index()].is_some());
    assert_ne!(allocation.regs[v0.index()], allocation.regs[v2.index()]);
}

#[test]
fn call_at_interval_start_blocks_scratch_and_caller_registers() {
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
