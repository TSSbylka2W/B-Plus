use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirFunction, MirTerminator};
use crate::opt_pgo::{Profile, apply_profile, reorder_blocks};
use bpc_hir::FunctionId;
use bpc_resolver::DefId;
use bpc_typecheck::{IntKind, Ty};

fn reg(index: usize) -> MirVReg {
    MirVReg::new(index)
}

fn function() -> MirFunction {
    let blocks = vec![
        MirBlock {
            instrs: vec![],
            terminator: Some(MirTerminator::Branch {
                condition: reg(0),
                then_block: MirBlockId::new(1),
                else_block: MirBlockId::new(2),
            }),
        },
        MirBlock {
            instrs: vec![],
            terminator: Some(MirTerminator::Return(Some(reg(1)))),
        },
        MirBlock {
            instrs: vec![],
            terminator: Some(MirTerminator::Return(Some(reg(2)))),
        },
    ];
    MirFunction {
        id: FunctionId::new(0),
        def: DefId::new(0),
        name: "hot".to_owned(),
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
        vregs: vec![
            crate::ir::MirVRegInfo::plain(Ty::Bool),
            crate::ir::MirVRegInfo::plain(Ty::Int(IntKind::I64)),
            crate::ir::MirVRegInfo::plain(Ty::Int(IntKind::I64)),
        ],
        slots: Vec::new(),
        blocks,
        entry: MirBlockId::new(0),
    }
}

#[test]
fn hot_blocks_move_toward_entry_and_targets_remap() {
    let mut function = function();
    assert!(reorder_blocks(&mut function, &[10, 1, 100]));
    assert_eq!(function.entry, MirBlockId::new(0));
    assert_eq!(
        function.blocks[0].terminator,
        Some(MirTerminator::Branch {
            condition: reg(0),
            then_block: MirBlockId::new(2),
            else_block: MirBlockId::new(1)
        })
    );
    assert_eq!(
        function.blocks[1].terminator,
        Some(MirTerminator::Return(Some(reg(2))))
    );
    assert_eq!(
        function.blocks[2].terminator,
        Some(MirTerminator::Return(Some(reg(1))))
    );
}

#[test]
fn already_hot_layout_is_unchanged() {
    let mut function = function();
    assert!(!reorder_blocks(&mut function, &[10, 100, 1]));
    assert_eq!(function.entry, MirBlockId::new(0));
}

#[test]
fn profile_reorders_matching_functions_only() {
    let mut program = crate::ir::MirProgram {
        globals: Vec::new(),
        functions: vec![function()],
        builtins: Vec::new(),
    };
    let profile = Profile {
        functions: std::collections::HashMap::from([("hot".to_owned(), vec![0, 1, 50])]),
    };
    assert_eq!(profile.hits("hot"), Some(&[0, 1, 50][..]));
    assert_eq!(apply_profile(&mut program, &profile), 1);
    assert_eq!(
        program.functions[0].blocks[1].terminator,
        Some(MirTerminator::Return(Some(reg(2))))
    );
}
