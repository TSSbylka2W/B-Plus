use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use bpc_mir::{MirVReg, VectorSimdKind};
use bpc_typecheck::Ty;

const SMAX_V8I32: &str = "declare <8 x i32> @llvm.smax.v8i32(<8 x i32>, <8 x i32>)";
const UMAX_V8I32: &str = "declare <8 x i32> @llvm.umax.v8i32(<8 x i32>, <8 x i32>)";
const SMAX_V4I32: &str = "declare <4 x i32> @llvm.smax.v4i32(<4 x i32>, <4 x i32>)";
const UMAX_V4I32: &str = "declare <4 x i32> @llvm.umax.v4i32(<4 x i32>, <4 x i32>)";
const UADD_V32I8: &str = "declare <32 x i8> @llvm.uadd.sat.v32i8(<32 x i8>, <32 x i8>)";
const USUB_V32I8: &str = "declare <32 x i8> @llvm.usub.sat.v32i8(<32 x i8>, <32 x i8>)";
const UADD_V16I8: &str = "declare <16 x i8> @llvm.uadd.sat.v16i8(<16 x i8>, <16 x i8>)";
const USUB_V16I8: &str = "declare <16 x i8> @llvm.usub.sat.v16i8(<16 x i8>, <16 x i8>)";

fn shape(ty: &Ty) -> Result<(u32, &'static str, bool), LlvmError> {
    let Some((element, lanes)) = ty.vector_parts() else {
        return Err(LlvmError::new("simd operation on non-vector type"));
    };
    let kind = element
        .int_kind()
        .ok_or_else(|| LlvmError::new("simd operation needs integer lanes"))?;
    let lane = match kind.size() {
        1 => "i8",
        4 => "i32",
        _ => return Err(LlvmError::new("unsupported simd lane width")),
    };
    Ok((u32::from(lanes), lane, kind.is_signed()))
}

impl FnEmitter<'_> {
    pub fn emit_vector_simd(
        &mut self,
        dest: MirVReg,
        kind: VectorSimdKind,
        left: MirVReg,
        right: MirVReg,
        ty: &Ty,
    ) -> Result<(), LlvmError> {
        let (lanes, lane, signed) = shape(ty)?;
        let vector = format!("<{lanes} x {lane}>");
        let dest_ptr = self.load_ptr(dest);
        let left_ptr = self.load_ptr(left);
        let right_ptr = self.load_ptr(right);
        let alias = self.alias_metadata(left);
        let first = self.fresh();
        self.push(format!(
            "  {first} = load {vector}, ptr {left_ptr}, align 16{alias}"
        ));
        let second = self.fresh();
        self.push(format!(
            "  {second} = load {vector}, ptr {right_ptr}, align 16"
        ));
        let result = match kind {
            VectorSimdKind::Max => {
                let (intrinsic, declaration) = max_intrinsic(lanes, signed)?;
                self.module.require_intrinsic(intrinsic, declaration);
                let value = self.fresh();
                self.push(format!(
                    "  {value} = call {vector} @{intrinsic}({vector} {first}, {vector} {second})"
                ));
                value
            }
            VectorSimdKind::SaturatingAdd | VectorSimdKind::SaturatingSubtract => {
                let (intrinsic, declaration) = sat_intrinsic(lanes, kind)?;
                self.module.require_intrinsic(intrinsic, declaration);
                let value = self.fresh();
                self.push(format!(
                    "  {value} = call {vector} @{intrinsic}({vector} {first}, {vector} {second})"
                ));
                value
            }
            VectorSimdKind::GaloisAdd | VectorSimdKind::GaloisSubtract => {
                self.emit_galois(lanes, kind, &first, &second)
            }
        };
        self.push(format!(
            "  store {vector} {result}, ptr {dest_ptr}, align 16"
        ));
        Ok(())
    }

    fn emit_galois(
        &mut self,
        lanes: u32,
        kind: VectorSimdKind,
        first: &str,
        second: &str,
    ) -> String {
        let vector = format!("<{lanes} x i32>");
        let op = if kind == VectorSimdKind::GaloisAdd {
            "add"
        } else {
            "sub"
        };
        let sum = self.fresh();
        self.push(format!("  {sum} = {op} {vector} {first}, {second}"));
        let high = self.galois_splat(lanes, 31);
        let shifted = self.fresh();
        self.push(format!("  {shifted} = lshr {vector} {sum}, {high}"));
        let mask = self.galois_splat(lanes, 0x7fff_ffff);
        let masked = self.fresh();
        self.push(format!("  {masked} = and {vector} {sum}, {mask}"));
        let folded = self.fresh();
        self.push(format!("  {folded} = add {vector} {masked}, {shifted}"));
        folded
    }

    fn galois_splat(&mut self, lanes: u32, value: u64) -> String {
        let vector = format!("<{lanes} x i32>");
        let scalar = self.fresh();
        self.push(format!(
            "  {scalar} = insertelement {vector} poison, i32 {value}, i32 0"
        ));
        let splat = self.fresh();
        self.push(format!(
            "  {splat} = shufflevector {vector} {scalar}, {vector} poison, <{lanes} x i32> zeroinitializer"
        ));
        splat
    }
}

fn max_intrinsic(lanes: u32, signed: bool) -> Result<(&'static str, &'static str), LlvmError> {
    match (lanes, signed) {
        (8, true) => Ok(("llvm.smax.v8i32", SMAX_V8I32)),
        (8, false) => Ok(("llvm.umax.v8i32", UMAX_V8I32)),
        (4, true) => Ok(("llvm.smax.v4i32", SMAX_V4I32)),
        (4, false) => Ok(("llvm.umax.v4i32", UMAX_V4I32)),
        _ => Err(LlvmError::new("unsupported simd max shape")),
    }
}

fn sat_intrinsic(
    lanes: u32,
    kind: VectorSimdKind,
) -> Result<(&'static str, &'static str), LlvmError> {
    match (lanes, kind) {
        (32, VectorSimdKind::SaturatingAdd) => Ok(("llvm.uadd.sat.v32i8", UADD_V32I8)),
        (32, VectorSimdKind::SaturatingSubtract) => Ok(("llvm.usub.sat.v32i8", USUB_V32I8)),
        (16, VectorSimdKind::SaturatingAdd) => Ok(("llvm.uadd.sat.v16i8", UADD_V16I8)),
        (16, VectorSimdKind::SaturatingSubtract) => Ok(("llvm.usub.sat.v16i8", USUB_V16I8)),
        _ => Err(LlvmError::new("unsupported saturating simd shape")),
    }
}
