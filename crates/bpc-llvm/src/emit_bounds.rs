use crate::emit_fn::FnEmitter;
use bpc_mir::MirVReg;

const MEMCPY_DECL: &str = "declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1 immarg)";
const MEMSET_DECL: &str = "declare void @llvm.memset.p0.i64(ptr, i8, i64, i1 immarg)";

impl FnEmitter<'_> {
    pub fn emit_bounds_check(&mut self, index: MirVReg, length: MirVReg) {
        let index_range = self
            .analysis
            .single_range
            .get(index.index())
            .copied()
            .flatten();
        let length_range = self
            .analysis
            .single_range
            .get(length.index())
            .copied()
            .flatten();
        if let (Some(index_range), Some(length_range)) = (index_range, length_range)
            && index_range.lo >= 0
            && length_range.lo > 0
            && index_range.hi < length_range.lo
        {
            return;
        }
        let index_value = self.load_i64(index);
        let length_value = self.load_i64(length);
        let in_bounds = self.fresh();
        let ok_label = self.fresh_label("bc_ok");
        let fail_label = self.fresh_label("bc_fail");
        let weights = self.module.branch_weights_node();
        self.push(format!(
            "  {in_bounds} = icmp ult i64 {index_value}, {length_value}"
        ));
        self.push(format!(
            "  br i1 {in_bounds}, label %{ok_label}, label %{fail_label}, !prof !{weights}"
        ));
        self.push(format!("{fail_label}:"));
        self.module
            .require_extern("bpc_c_abort", "declare void @bpc_c_abort() noreturn");
        self.push("  call void @bpc_c_abort()".to_owned());
        self.push("  unreachable".to_owned());
        self.push(format!("{ok_label}:"));
        self.active_label = ok_label;
    }

    pub fn emit_mem_copy(&mut self, dest: MirVReg, source: MirVReg, bytes: u64) {
        if bytes == 0 {
            return;
        }
        let destination = self.load_ptr(dest);
        let origin = self.load_ptr(source);
        self.module
            .require_intrinsic("llvm.memcpy.p0.p0.i64", MEMCPY_DECL);
        self.push(format!(
            "  call void @llvm.memcpy.p0.p0.i64(ptr {destination}, ptr {origin}, i64 {bytes}, i1 false)"
        ));
    }

    pub fn emit_zero(&mut self, address: MirVReg, bytes: u64) {
        if bytes == 0 {
            return;
        }
        let destination = self.load_ptr(address);
        self.module
            .require_intrinsic("llvm.memset.p0.i64", MEMSET_DECL);
        self.push(format!(
            "  call void @llvm.memset.p0.i64(ptr {destination}, i8 0, i64 {bytes}, i1 false)"
        ));
    }
}
