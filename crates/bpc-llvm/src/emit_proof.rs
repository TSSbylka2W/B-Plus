use crate::emit_fn::FnEmitter;
use crate::support::I64;
use bpc_mir::MirVReg;

const ASSUME_DECL: &str = "declare void @llvm.assume(i1)";

impl FnEmitter<'_> {
    pub fn assume_range(&mut self, value: &str, lo: i64, hi: i64) {
        if lo >= hi || (lo == i64::MIN && hi == i64::MAX) {
            return;
        }
        self.module.require_intrinsic("llvm.assume", ASSUME_DECL);
        let lower = self.fresh();
        self.push(format!("  {lower} = icmp sge i64 {value}, {lo}"));
        let upper = self.fresh();
        self.push(format!("  {upper} = icmp sle i64 {value}, {hi}"));
        let both = self.fresh();
        self.push(format!("  {both} = and i1 {lower}, {upper}"));
        self.push(format!("  call void @llvm.assume(i1 {both})"));
    }

    pub fn emit_entry_assumes(&mut self) {
        for (index, param) in self.function.params.iter().copied().enumerate() {
            let Some((lo, hi)) = self.function.param_ranges.get(index).copied().flatten() else {
                continue;
            };
            if lo > hi || self.vtype(param) != I64 {
                continue;
            }
            let value = self.load_i64(param);
            self.assume_range(&value, lo, hi);
        }
    }

    pub fn needs_range_assume(
        &self,
        block: usize,
        position: usize,
        instr: &bpc_mir::MirInstr,
        dest: MirVReg,
    ) -> bool {
        let Some(facts) = self.facts.get(block).and_then(|row| row.get(position)) else {
            return false;
        };
        if self.vtype(dest) != I64 || facts.range.is_none() {
            return false;
        }
        match instr {
            bpc_mir::MirInstr::Const { .. }
            | bpc_mir::MirInstr::Copy { .. }
            | bpc_mir::MirInstr::Call { .. }
            | bpc_mir::MirInstr::VectorCompare { .. } => false,
            bpc_mir::MirInstr::Binary { op, .. } => !matches!(
                op,
                bpc_parser::ast::BinaryOp::Equal
                    | bpc_parser::ast::BinaryOp::NotEqual
                    | bpc_parser::ast::BinaryOp::Less
                    | bpc_parser::ast::BinaryOp::LessEqual
                    | bpc_parser::ast::BinaryOp::Greater
                    | bpc_parser::ast::BinaryOp::GreaterEqual
                    | bpc_parser::ast::BinaryOp::LogicalAnd
                    | bpc_parser::ast::BinaryOp::LogicalOr
            ),
            bpc_mir::MirInstr::Unary { op, .. } => !matches!(op, bpc_parser::ast::UnaryOp::Not),
            bpc_mir::MirInstr::Cast { target, .. } => !matches!(target, bpc_typecheck::Ty::Bool),
            bpc_mir::MirInstr::Load { ty, .. } => !matches!(
                ty,
                bpc_typecheck::Ty::Int(bpc_typecheck::IntKind::I64 | bpc_typecheck::IntKind::U64)
                    | bpc_typecheck::Ty::Bool
            ),
            _ => true,
        }
    }

    pub fn assume_node_range(&mut self, dest: MirVReg, block: usize, position: usize) {
        let Some(range) = self
            .facts
            .get(block)
            .and_then(|row| row.get(position))
            .and_then(|facts| facts.range)
        else {
            return;
        };
        if self.vtype(dest) != I64 {
            return;
        }
        let promoted = self
            .ssa
            .promoted
            .get(dest.index())
            .copied()
            .unwrap_or(false);
        let value = if promoted {
            self.ssa
                .def_name(block, position)
                .map_or_else(|| "poison".to_owned(), |name| self.resolve_value(name))
        } else {
            self.load_i64(dest)
        };
        self.assume_range(&value, range.lo, range.hi);
    }
}
