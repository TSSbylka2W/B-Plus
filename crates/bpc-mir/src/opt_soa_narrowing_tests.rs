use crate::ids::{MirBlockId, MirSlotId, MirVReg};
use crate::ir::{MirBlock, MirFunction, MirInstr, MirSlot, MirTerminator, MirVRegInfo};
use crate::opt_soa_narrowing::narrow_slots;
use bpc_hir::FunctionId;
use bpc_resolver::DefId;
use bpc_typecheck::{IntKind, Ty};

fn reg(index: usize) -> MirVReg {
    MirVReg::new(index)
}

fn store_load(address: MirVReg, dest: MirVReg) -> MirInstr {
    MirInstr::Load {
        dest,
        address,
        ty: Ty::Int(IntKind::I64),
    }
}

#[test]
fn moves_hot_slot_field_first_and_narrows_slot() {
    let vregs = vec![MirVRegInfo::plain(Ty::Int(IntKind::I64)); 8];
    let mut slot = MirSlot {
        bytes: 24,
        align: 8,
        unique: false,
        disjoint: false,
    };
    let blocks = vec![
        MirBlock {
            instrs: vec![
                MirInstr::SlotAddr {
                    dest: reg(0),
                    slot: MirSlotId::new(0),
                },
                MirInstr::Offset {
                    dest: reg(1),
                    base: reg(0),
                    bytes: 8,
                },
                store_load(reg(1), reg(2)),
            ],
            terminator: Some(MirTerminator::Goto(MirBlockId::new(1))),
        },
        MirBlock {
            instrs: vec![],
            terminator: Some(MirTerminator::Branch {
                condition: reg(2),
                then_block: MirBlockId::new(2),
                else_block: MirBlockId::new(3),
            }),
        },
        MirBlock {
            instrs: vec![
                MirInstr::SlotAddr {
                    dest: reg(3),
                    slot: MirSlotId::new(0),
                },
                MirInstr::Offset {
                    dest: reg(4),
                    base: reg(3),
                    bytes: 16,
                },
                store_load(reg(4), reg(5)),
            ],
            terminator: Some(MirTerminator::Goto(MirBlockId::new(1))),
        },
        MirBlock {
            instrs: vec![],
            terminator: Some(MirTerminator::Return(None)),
        },
    ];
    let mut function = MirFunction {
        id: FunctionId::new(0),
        def: DefId::new(0),
        name: "test".to_owned(),
        params: Vec::new(),
        param_ranges: Vec::new(),
        param_min_lengths: Vec::new(),
        return_range: None,
        total: false,
        secret: false,
        sret: None,
        return_type: Ty::Void,
        vregs,
        slots: vec![slot.clone()],
        blocks,
        entry: MirBlockId::new(0),
        algebra: bpc_hir::AlgebraMode::None,
        neuro_flags: bpc_hir::NeuroFlags::NONE,
    };
    assert!(narrow_slots(&mut function));
    slot = function.slots[0].clone();
    assert_eq!(slot.bytes, 16);
    let hot = function.blocks[2]
        .instrs
        .iter()
        .find_map(|instr| match instr {
            MirInstr::Offset { dest, bytes, .. } if *dest == reg(4) => Some(*bytes),
            _ => None,
        });
    assert_eq!(hot, Some(0));
    let cold = function.blocks[0]
        .instrs
        .iter()
        .find_map(|instr| match instr {
            MirInstr::Offset { dest, bytes, .. } if *dest == reg(1) => Some(*bytes),
            _ => None,
        });
    assert_eq!(cold, Some(8));
}
