use crate::ids::{MirBlockId, MirSlotId, MirVReg};
use crate::ir::{
    MirBlock, MirConst, MirFunction, MirInstr, MirProgram, MirSlot, MirTerminator, MirVRegInfo,
};
use crate::opt_fuzz_ops::push_random_op;
use bpc_hir::FunctionId;
use bpc_parser::ast::BinaryOp;
use bpc_resolver::DefId;
use bpc_typecheck::{IntKind, Ty};

pub struct Generator {
    seed: u64,
    vregs: Vec<MirVRegInfo>,
}

impl Generator {
    pub fn next(&mut self) -> u64 {
        let mut value = self.seed;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.seed = value;
        value
    }

    pub fn pick(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % limit as u64).unwrap_or(0)
    }

    pub fn fresh(&mut self, ty: Ty) -> MirVReg {
        let reg = MirVReg::new(self.vregs.len());
        self.vregs.push(MirVRegInfo {
            ty,
            unique: false,
            disjoint: false,
        });
        reg
    }
}

pub fn i64_type() -> Ty {
    Ty::Int(IntKind::I64)
}

pub fn addr_type() -> Ty {
    Ty::Int(IntKind::U64)
}

pub fn push_const(generator: &mut Generator, instrs: &mut Vec<MirInstr>, value: u64) -> MirVReg {
    let dest = generator.fresh(i64_type());
    instrs.push(MirInstr::Const {
        dest,
        value: MirConst::Int(value),
    });
    dest
}

fn emit_exit(generator: &mut Generator, block: &mut MirBlock, base: MirVReg, acc_a: MirVReg) {
    let zero = push_const(generator, &mut block.instrs, 0);
    let address = generator.fresh(addr_type());
    block.instrs.push(MirInstr::Index {
        dest: address,
        base,
        index: zero,
        scale: 8,
    });
    let loaded = generator.fresh(i64_type());
    block.instrs.push(MirInstr::Load {
        dest: loaded,
        address,
        ty: i64_type(),
    });
    let result = generator.fresh(i64_type());
    block.instrs.push(MirInstr::Binary {
        dest: result,
        op: BinaryOp::Add,
        left: acc_a,
        right: loaded,
    });
    block.terminator = Some(MirTerminator::Return(Some(result)));
}

pub fn generate_program(seed: u64) -> MirProgram {
    let mut generator = Generator {
        seed: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1),
        vregs: Vec::new(),
    };
    let dynamic = generator.next() & 1 == 0;
    let limit = generator.next() % 6;
    let param = if dynamic {
        Some(generator.fresh(i64_type()))
    } else {
        None
    };
    let mut blocks: Vec<MirBlock> = (0..5)
        .map(|_| MirBlock {
            instrs: Vec::new(),
            terminator: None,
        })
        .collect();
    let base = generator.fresh(addr_type());
    blocks[0].instrs.push(MirInstr::SlotAddr {
        dest: base,
        slot: MirSlotId::new(0),
    });
    blocks[0].instrs.push(MirInstr::Zero {
        address: base,
        bytes: 64,
    });
    let seed_a = generator.next() % 17;
    let seed_b = generator.next() % 17;
    let acc_a = push_const(&mut generator, &mut blocks[0].instrs, seed_a);
    let acc_b = push_const(&mut generator, &mut blocks[0].instrs, seed_b);
    let limit_reg =
        param.unwrap_or_else(|| push_const(&mut generator, &mut blocks[0].instrs, limit));
    let index = push_const(&mut generator, &mut blocks[0].instrs, 0);
    let eight = push_const(&mut generator, &mut blocks[0].instrs, 8);
    blocks[0].terminator = Some(MirTerminator::Goto(MirBlockId::new(1)));
    let one = push_const(&mut generator, &mut blocks[1].instrs, 1);
    let condition = generator.fresh(Ty::Bool);
    blocks[1].instrs.push(MirInstr::Binary {
        dest: condition,
        op: BinaryOp::Less,
        left: index,
        right: limit_reg,
    });
    blocks[1].terminator = Some(MirTerminator::Branch {
        condition,
        then_block: MirBlockId::new(2),
        else_block: MirBlockId::new(4),
    });
    let accumulators = [acc_a, acc_b];
    let operations = 2 + generator.pick(5);
    for _ in 0..operations {
        push_random_op(
            &mut generator,
            &mut blocks[2].instrs,
            base,
            index,
            eight,
            accumulators,
        );
    }
    blocks[2].terminator = Some(MirTerminator::Goto(MirBlockId::new(3)));
    blocks[3].instrs.push(MirInstr::Binary {
        dest: index,
        op: BinaryOp::Add,
        left: index,
        right: one,
    });
    blocks[3].terminator = Some(MirTerminator::Goto(MirBlockId::new(1)));
    emit_exit(&mut generator, &mut blocks[4], base, acc_a);
    let function = MirFunction {
        id: FunctionId::new(0),
        def: DefId::new(0),
        name: "fuzz".to_owned(),
        params: param.into_iter().collect(),
        param_ranges: if dynamic { vec![None] } else { Vec::new() },
        param_min_lengths: Vec::new(),
        return_range: None,
        total: false,
        secret: false,
        algebra: bpc_hir::AlgebraMode::None,
        neuro_flags: bpc_hir::NeuroFlags::NONE,
        sret: None,
        return_type: i64_type(),
        vregs: generator.vregs,
        slots: vec![MirSlot {
            bytes: 64,
            align: 8,
            unique: false,
            disjoint: false,
        }],
        blocks,
        entry: MirBlockId::new(0),
    };
    MirProgram {
        globals: Vec::new(),
        functions: vec![function],
        builtins: Vec::new(),
    }
}
