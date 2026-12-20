use crate::emit_fn::FnEmitter;
use crate::support::I64;
use bpc_mir::MirVReg;

const ASSUME_DECL: &str = "declare void @llvm.assume(i1)";

impl FnEmitter<'_> {
    pub fn assume_range(&mut self, value: &str, lo: i64, hi: i64) {
        if lo > hi || (lo == i64::MIN && hi == i64::MAX) {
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

    pub fn assume_aligned(&mut self, pointer: &str, align: u64) {
        if align <= 1 || !align.is_power_of_two() {
            return;
        }
        self.module.require_intrinsic("llvm.assume", ASSUME_DECL);
        let address = self.fresh();
        self.push(format!("  {address} = ptrtoint ptr {pointer} to i64"));
        let low = self.fresh();
        self.push(format!("  {low} = and i64 {address}, {}", align - 1));
        let zero = self.fresh();
        self.push(format!("  {zero} = icmp eq i64 {low}, 0"));
        self.push(format!("  call void @llvm.assume(i1 {zero})"));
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
        let value = self.load_i64(dest);
        self.assume_range(&value, range.lo, range.hi);
    }

    pub fn assume_return_range(
        &mut self,
        value: &str,
        ty: &'static str,
        range: Option<(i64, i64)>,
    ) {
        if ty != I64 {
            return;
        }
        if let Some((lo, hi)) = range {
            self.assume_range(value, lo, hi);
        }
    }
}
