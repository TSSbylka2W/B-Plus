use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use bpc_mir::{MirVReg, VectorSimdKind};
use bpc_typecheck::{IntKind, Ty, VectorElement};

const SMAX_V8I32: &str = "declare <8 x i32> @llvm.smax.v8i32(<8 x i32>, <8 x i32>)";
const UMAX_V8I32: &str = "declare <8 x i32> @llvm.umax.v8i32(<8 x i32>, <8 x i32>)";
const SMAX_V4I32: &str = "declare <4 x i32> @llvm.smax.v4i32(<4 x i32>, <4 x i32>)";
const UMAX_V4I32: &str = "declare <4 x i32> @llvm.umax.v4i32(<4 x i32>, <4 x i32>)";
const UADD_V32I8: &str = "declare <32 x i8> @llvm.uadd.sat.v32i8(<32 x i8>, <32 x i8>)";
const USUB_V32I8: &str = "declare <32 x i8> @llvm.usub.sat.v32i8(<32 x i8>, <32 x i8>)";
const UADD_V16I8: &str = "declare <16 x i8> @llvm.uadd.sat.v16i8(<16 x i8>, <16 x i8>)";
const USUB_V16I8: &str = "declare <16 x i8> @llvm.usub.sat.v16i8(<16 x i8>, <16 x i8>)";

#[derive(Clone, Copy)]
pub struct VectorShape {
    pub lanes: u32,
    pub lane: &'static str,
    pub element: VectorElement,
}

impl VectorShape {
    fn from_ty(ty: &Ty) -> Result<Self, LlvmError> {
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(LlvmError::new("simd operation on non-vector type"));
        };
        let lane = match element {
            VectorElement::Int(kind) if kind.size() == 1 => "i8",
            VectorElement::Int(kind) if kind.size() == 2 => "i16",
            VectorElement::Int(kind) if kind.size() == 4 => "i32",
            VectorElement::Int(kind) if kind.size() == 8 => "i64",
            VectorElement::Int(_) => return Err(LlvmError::new("unsupported simd lane width")),
            VectorElement::F32 => "float",
            VectorElement::F64 => "double",
        };
        Ok(Self {
            lanes: u32::from(lanes),
            lane,
            element,
        })
    }

    pub fn vector(&self) -> String {
        format!("<{} x {}>", self.lanes, self.lane)
    }

    pub fn align(&self) -> u64 {
        if self.element.size().saturating_mul(u64::from(self.lanes)) >= 16 {
            16
        } else {
            1
        }
    }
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
        let shape = VectorShape::from_ty(ty)?;
        match kind {
            VectorSimdKind::Movemask => self.emit_movemask(dest, left, shape),
            VectorSimdKind::ReduceMax => self.emit_reduce_max(dest, left, shape),
            VectorSimdKind::Cmpeq => self.emit_cmpeq(dest, left, right, shape),
            VectorSimdKind::Max
            | VectorSimdKind::SaturatingAdd
            | VectorSimdKind::SaturatingSubtract
            | VectorSimdKind::GaloisAdd
            | VectorSimdKind::GaloisSubtract => {
                self.emit_simd_pair(dest, kind, left, right, shape)?;
            }
        }
        Ok(())
    }

    pub fn load_pair(
        &mut self,
        left: MirVReg,
        right: MirVReg,
        shape: VectorShape,
    ) -> (String, String, String, u64) {
        let vector = shape.vector();
        let align = shape.align();
        let left_ptr = self.load_ptr(left);
        let right_ptr = self.load_ptr(right);
        let alias = self.alias_metadata(left);
        let first = self.fresh();
        self.push(format!(
            "  {first} = load {vector}, ptr {left_ptr}, align {align}{alias}"
        ));
        let second = self.fresh();
        self.push(format!(
            "  {second} = load {vector}, ptr {right_ptr}, align {align}"
        ));
        (vector, first, second, align)
    }

    fn emit_cmpeq(&mut self, dest: MirVReg, left: MirVReg, right: MirVReg, shape: VectorShape) {
        let (vector, first, second, align) = self.load_pair(left, right, shape);
        let compared = self.fresh();
        let predicate = if shape.element.is_float() {
            "fcmp oeq"
        } else {
            "icmp eq"
        };
        self.push(format!(
            "  {compared} = {predicate} {vector} {first}, {second}"
        ));
        let int_lane = if shape.element.is_float() {
            if shape.element.size() == 4 {
                "i32"
            } else {
                "i64"
            }
        } else {
            shape.lane
        };
        let lanes = shape.lanes;
        let int_vector = format!("<{lanes} x {int_lane}>");
        let expanded = self.fresh();
        self.push(format!(
            "  {expanded} = sext <{lanes} x i1> {compared} to {int_vector}"
        ));
        let result = if shape.element.is_float() {
            let converted = self.fresh();
            self.push(format!(
                "  {converted} = bitcast {int_vector} {expanded} to {vector}"
            ));
            converted
        } else {
            expanded
        };
        let dest_ptr = self.load_ptr(dest);
        self.push(format!(
            "  store {vector} {result}, ptr {dest_ptr}, align {align}"
        ));
    }

    fn emit_simd_pair(
        &mut self,
        dest: MirVReg,
        kind: VectorSimdKind,
        left: MirVReg,
        right: MirVReg,
        shape: VectorShape,
    ) -> Result<(), LlvmError> {
        let (vector, first, second, align) = self.load_pair(left, right, shape);
        let result = match kind {
            VectorSimdKind::Max => {
                self.emit_max_value(&vector, shape.element, shape.lanes, &first, &second)?
            }
            VectorSimdKind::SaturatingAdd | VectorSimdKind::SaturatingSubtract => {
                self.emit_sat_value(shape, kind, &first, &second)?
            }
            VectorSimdKind::GaloisAdd | VectorSimdKind::GaloisSubtract => {
                if !matches!(
                    shape.element,
                    VectorElement::Int(IntKind::I32 | IntKind::U32)
                ) {
                    return Err(LlvmError::new("Galois vector op requires i32 lanes"));
                }
                self.emit_galois(shape.lanes, kind, &first, &second)
            }
            _ => return Err(LlvmError::new("unsupported simd pair operation")),
        };
        let dest_ptr = self.load_ptr(dest);
        self.push(format!(
            "  store {vector} {result}, ptr {dest_ptr}, align {align}"
        ));
        Ok(())
    }

    fn emit_max_value(
        &mut self,
        vector: &str,
        element: VectorElement,
        lanes: u32,
        first: &str,
        second: &str,
    ) -> Result<String, LlvmError> {
        if let Some(kind) = element.int_kind()
            && kind.size() == 4
            && (lanes == 4 || lanes == 8)
        {
            let (intrinsic, declaration) = max_intrinsic(lanes, kind.is_signed())?;
            self.module.require_intrinsic(intrinsic, declaration);
            let value = self.fresh();
            self.push(format!(
                "  {value} = call {vector} @{intrinsic}({vector} {first}, {vector} {second})"
            ));
            return Ok(value);
        }
        let predicate = if element.is_float() {
            "fcmp ogt"
        } else if element.int_kind().is_some_and(|kind| kind.is_signed()) {
            "icmp sgt"
        } else {
            "icmp ugt"
        };
        let greater = self.fresh();
        self.push(format!(
            "  {greater} = {predicate} {vector} {second}, {first}"
        ));
        let value = self.fresh();
        self.push(format!(
            "  {value} = select <{lanes} x i1> {greater}, {vector} {second}, {vector} {first}"
        ));
        Ok(value)
    }

    pub(crate) fn splat_vector(&mut self, lanes: u32, lane: &str, value: &str) -> String {
        let vector = format!("<{lanes} x {lane}>");
        let scalar = self.fresh();
        self.push(format!(
            "  {scalar} = insertelement {vector} poison, {lane} {value}, i32 0"
        ));
        let splat = self.fresh();
        self.push(format!(
            "  {splat} = shufflevector {vector} {scalar}, {vector} poison, <{lanes} x i32> zeroinitializer"
        ));
        splat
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
        let high = self.splat_vector(lanes, "i32", "31");
        let shifted = self.fresh();
        self.push(format!("  {shifted} = lshr {vector} {sum}, {high}"));
        let mask = self.splat_vector(lanes, "i32", "2147483647");
        let masked = self.fresh();
        self.push(format!("  {masked} = and {vector} {sum}, {mask}"));
        let folded = self.fresh();
        self.push(format!("  {folded} = add {vector} {masked}, {shifted}"));
        folded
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

pub fn sat_intrinsic(lanes: u32, kind: VectorSimdKind) -> Option<(&'static str, &'static str)> {
    match (lanes, kind) {
        (32, VectorSimdKind::SaturatingAdd) => Some(("llvm.uadd.sat.v32i8", UADD_V32I8)),
        (32, VectorSimdKind::SaturatingSubtract) => Some(("llvm.usub.sat.v32i8", USUB_V32I8)),
        (16, VectorSimdKind::SaturatingAdd) => Some(("llvm.uadd.sat.v16i8", UADD_V16I8)),
        (16, VectorSimdKind::SaturatingSubtract) => Some(("llvm.usub.sat.v16i8", USUB_V16I8)),
        _ => None,
    }
}
