use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use crate::support::I64;
use bpc_mir::MirVReg;
use bpc_typecheck::Ty;

const PSHUFB_256: &str = "declare <32 x i8> @llvm.x86.avx2.pshuf.b(<32 x i8>, <32 x i8>)";
const PSHUFB_128: &str = "declare <16 x i8> @llvm.x86.ssse3.pshuf.b.128(<16 x i8>, <16 x i8>)";

fn scanner_shape(ty: &Ty) -> Result<(u32, u32), LlvmError> {
    let width = match ty.fixed_bytes() {
        Some(16) => 16,
        Some(32) => 32,
        _ => return Err(LlvmError::new("scanner requires a 16 or 32 byte operand")),
    };
    let align = if ty.is_vector() { 16 } else { 1 };
    Ok((width, align))
}

impl FnEmitter<'_> {
    pub fn emit_scan_eq(
        &mut self,
        dest: MirVReg,
        source: MirVReg,
        byte: MirVReg,
        ty: &Ty,
    ) -> Result<(), LlvmError> {
        let (width, align) = scanner_shape(ty)?;
        let vector = format!("<{width} x i8>");
        let bits = format!("<{width} x i1>");
        let source_ptr = self.load_ptr(source);
        let loaded = self.fresh();
        self.push(format!(
            "  {loaded} = load {vector}, ptr {source_ptr}, align {align}"
        ));
        let raw = self.load_reg(byte);
        let narrowed = self.fresh();
        self.push(format!("  {narrowed} = trunc i64 {raw} to i8"));
        let inserted = self.fresh();
        self.push(format!(
            "  {inserted} = insertelement {vector} poison, i8 {narrowed}, i32 0"
        ));
        let splat = self.fresh();
        self.push(format!(
            "  {splat} = shufflevector {vector} {inserted}, {vector} poison, <{width} x i32> zeroinitializer"
        ));
        let compared = self.fresh();
        self.push(format!("  {compared} = icmp eq {vector} {loaded}, {splat}"));
        let packed = self.fresh();
        let packed_ty = if width == 32 { "i32" } else { "i16" };
        self.push(format!(
            "  {packed} = bitcast {bits} {compared} to {packed_ty}"
        ));
        let widened = self.fresh();
        self.push(format!("  {widened} = zext {packed_ty} {packed} to i64"));
        self.store_reg_typed(dest, widened, I64);
        Ok(())
    }

    pub fn emit_shuffle_lut(
        &mut self,
        dest: MirVReg,
        data: MirVReg,
        table: MirVReg,
        ty: &Ty,
    ) -> Result<(), LlvmError> {
        let (width, align) = scanner_shape(ty)?;
        let (intrinsic, declaration) = if width == 32 {
            ("llvm.x86.avx2.pshuf.b", PSHUFB_256)
        } else {
            ("llvm.x86.ssse3.pshuf.b.128", PSHUFB_128)
        };
        self.module.require_intrinsic(intrinsic, declaration);
        let vector = format!("<{width} x i8>");
        let data_ptr = self.load_ptr(data);
        let table_ptr = self.load_ptr(table);
        let dest_ptr = self.load_ptr(dest);
        let data_value = self.fresh();
        self.push(format!(
            "  {data_value} = load {vector}, ptr {data_ptr}, align {align}"
        ));
        let table_value = self.fresh();
        self.push(format!(
            "  {table_value} = load {vector}, ptr {table_ptr}, align {align}"
        ));
        let result = self.fresh();
        self.push(format!(
            "  {result} = call {vector} @{intrinsic}({vector} {table_value}, {vector} {data_value})"
        ));
        self.push(format!(
            "  store {vector} {result}, ptr {dest_ptr}, align {align}"
        ));
        Ok(())
    }
}
