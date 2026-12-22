use crate::analysis::dest_of;
use crate::emit_fn::FnEmitter;
use crate::support::I64;
use bpc_mir::{MirConst, MirFunction, MirInstr, MirVReg};
use bpc_parser::ast::BinaryOp;

const MASK32: u64 = 0xffff_ffff;
const FSHL_I32: &str = "llvm.fshl.i32";
const FSHL_DECL: &str = "declare i32 @llvm.fshl.i32(i32, i32, i32)";

fn single_def(function: &MirFunction, reg: MirVReg) -> Option<&MirInstr> {
    let mut found = None;
    for block in &function.blocks {
        for instr in &block.instrs {
            if dest_of(instr) == Some(reg) {
                if found.is_some() {
                    return None;
                }
                found = Some(instr);
            }
        }
    }
    found
}

fn resolve_copy(function: &MirFunction, mut reg: MirVReg) -> MirVReg {
    for _ in 0..8 {
        match single_def(function, reg) {
            Some(MirInstr::Copy { source, .. }) if *source != reg => reg = *source,
            _ => break,
        }
    }
    reg
}

fn const_of(function: &MirFunction, reg: MirVReg) -> Option<u64> {
    match single_def(function, resolve_copy(function, reg))? {
        MirInstr::Const {
            value: MirConst::Int(bits),
            ..
        } => Some(*bits),
        _ => None,
    }
}

fn shift_def(function: &MirFunction, reg: MirVReg, op: BinaryOp) -> Option<(&MirVReg, &MirVReg)> {
    match single_def(function, resolve_copy(function, reg))? {
        MirInstr::Binary {
            op: found,
            left,
            right,
            ..
        } if *found == op => Some((left, right)),
        _ => None,
    }
}

fn matches_shr_count(
    function: &MirFunction,
    count: MirVReg,
    shift_count: MirVReg,
    amount: u64,
) -> bool {
    if const_of(function, count) == Some(32 - amount) {
        return true;
    }
    let resolved = resolve_copy(function, count);
    let shift_resolved = resolve_copy(function, shift_count);
    match single_def(function, resolved) {
        Some(MirInstr::Binary {
            op: BinaryOp::Subtract,
            left,
            right,
            ..
        }) => {
            const_of(function, *left) == Some(32)
                && (resolve_copy(function, *right) == shift_resolved
                    || const_of(function, *right) == Some(amount))
        }
        _ => false,
    }
}

fn find_rotate(function: &MirFunction, left: MirVReg, right: MirVReg) -> Option<(MirVReg, u32)> {
    let other = if const_of(function, left) == Some(MASK32) {
        right
    } else if const_of(function, right) == Some(MASK32) {
        left
    } else {
        return None;
    };
    let or_reg = resolve_copy(function, other);
    let MirInstr::Binary {
        op: BinaryOp::BitOr,
        left: first,
        right: second,
        ..
    } = single_def(function, or_reg)?
    else {
        return None;
    };
    for (shl_reg, shr_reg) in [(*first, *second), (*second, *first)] {
        let Some((x, n)) = shift_def(function, shl_reg, BinaryOp::ShiftLeft) else {
            continue;
        };
        let Some((y, m)) = shift_def(function, shr_reg, BinaryOp::ShiftRight) else {
            continue;
        };
        let value = resolve_copy(function, *x);
        if value != resolve_copy(function, *y) {
            continue;
        }
        let Some(amount) = const_of(function, *n) else {
            continue;
        };
        if (1..=31).contains(&amount) && matches_shr_count(function, *m, *n, amount) {
            return u32::try_from(amount).ok().map(|amount| (value, amount));
        }
    }
    None
}

impl FnEmitter<'_> {
    pub(super) fn try_emit_rotate(
        &mut self,
        block: usize,
        position: usize,
        dest: MirVReg,
        left: MirVReg,
        right: MirVReg,
    ) -> bool {
        let Some((value, amount)) = find_rotate(self.function, left, right) else {
            return false;
        };
        if self.vtype(value) != I64 {
            return false;
        }
        let x = self.load_i64(value);
        let compact = self
            .range_at(block, position, value)
            .is_some_and(|range| range.lo >= 0 && range.hi <= 0xffff_ffff);
        let result = if compact {
            let low = self.fresh();
            self.push(format!("  {low} = trunc i64 {x} to i32"));
            self.module.require_intrinsic(FSHL_I32, FSHL_DECL);
            let rotated = self.fresh();
            self.push(format!(
                "  {rotated} = call i32 @{FSHL_I32}(i32 {low}, i32 {low}, i32 {amount})"
            ));
            let extended = self.fresh();
            self.push(format!("  {extended} = zext i32 {rotated} to i64"));
            extended
        } else {
            let shifted_right = self.fresh();
            self.push(format!("  {shifted_right} = ashr i64 {x}, {}", 32 - amount));
            let shifted_left = self.fresh();
            self.push(format!("  {shifted_left} = shl i64 {x}, {amount}"));
            let combined = self.fresh();
            self.push(format!(
                "  {combined} = or i64 {shifted_right}, {shifted_left}"
            ));
            let narrow = self.fresh();
            self.push(format!("  {narrow} = trunc i64 {combined} to i32"));
            let extended = self.fresh();
            self.push(format!("  {extended} = zext i32 {narrow} to i64"));
            extended
        };
        self.store_reg_typed(dest, result, I64);
        true
    }
}
