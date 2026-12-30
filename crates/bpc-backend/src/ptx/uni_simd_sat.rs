use crate::error::BackendError;
use crate::ptx::uni::Uni;
use bpc_mir::VectorSimdKind;
use bpc_typecheck::{IntKind, VectorElement};
use std::fmt::Write;

impl Uni<'_> {
    pub fn emit_simd_max_lane(
        &mut self,
        element: VectorElement,
        lhs: &str,
        rhs: &str,
        result: &str,
    ) {
        match element {
            VectorElement::F32 => {
                let pred = self.new_p();
                let _ = writeln!(self.out, "    setp.gt.f32 {pred}, {rhs}, {lhs};");
                let _ = writeln!(self.out, "    selp.f32 {result}, {rhs}, {lhs}, {pred};");
            }
            VectorElement::F64 => {
                let pred = self.new_p();
                let _ = writeln!(self.out, "    setp.gt.f64 {pred}, {rhs}, {lhs};");
                let _ = writeln!(self.out, "    selp.f64 {result}, {rhs}, {lhs}, {pred};");
            }
            VectorElement::Int(kind) => {
                let suffix = if signed_kind(kind) {
                    if kind.bits() == 64 { "s64" } else { "s32" }
                } else if kind.bits() == 64 {
                    "u64"
                } else {
                    "u32"
                };
                let _ = writeln!(self.out, "    max.{suffix} {result}, {lhs}, {rhs};");
            }
        }
    }

    pub fn emit_simd_saturate_lane(
        &mut self,
        kind: VectorSimdKind,
        element: VectorElement,
        lhs: &str,
        rhs: &str,
        result: &str,
    ) -> Result<(), BackendError> {
        let VectorElement::Int(int_kind) = element else {
            return Err(BackendError::new("saturating simd requires integer lanes"));
        };
        let signed = signed_kind(int_kind);
        let add = kind == VectorSimdKind::SaturatingAdd;
        if int_kind.bits() <= 32 {
            self.emit_saturate_narrow(int_kind.bits(), signed, add, lhs, rhs, result);
            return Ok(());
        }
        self.emit_saturate_wide(signed, add, lhs, rhs, result);
        Ok(())
    }

    fn emit_saturate_narrow(
        &mut self,
        bits: u32,
        signed: bool,
        add: bool,
        lhs: &str,
        rhs: &str,
        result: &str,
    ) {
        let left = self.new_rd();
        let right = self.new_rd();
        if signed {
            let _ = writeln!(self.out, "    cvt.s64.s32 {left}, {lhs};");
            let _ = writeln!(self.out, "    cvt.s64.s32 {right}, {rhs};");
        } else {
            let _ = writeln!(self.out, "    cvt.u64.u32 {left}, {lhs};");
            let _ = writeln!(self.out, "    cvt.u64.u32 {right}, {rhs};");
        }
        let clamped = if signed {
            self.saturate_narrow_signed(bits, add, &left, &right)
        } else {
            self.saturate_narrow_unsigned(bits, add, &left, &right)
        };
        let low = self.new_r();
        let high = self.new_r();
        let _ = writeln!(self.out, "    mov.b64 {{{low}, {high}}}, {clamped};");
        let _ = writeln!(self.out, "    mov.b32 {result}, {low};");
    }

    fn saturate_narrow_signed(&mut self, bits: u32, add: bool, left: &str, right: &str) -> String {
        let raw = self.new_rd();
        let op = if add { "add.s64" } else { "sub.s64" };
        let _ = writeln!(self.out, "    {op} {raw}, {left}, {right};");
        let min_reg = self.new_rd();
        let max_reg = self.new_rd();
        let min_value = -(1_i64 << (bits - 1));
        let max_value = (1_i64 << (bits - 1)) - 1;
        let _ = writeln!(
            self.out,
            "    mov.b64 {min_reg}, 0x{:016X};",
            min_value.cast_unsigned()
        );
        let _ = writeln!(
            self.out,
            "    mov.b64 {max_reg}, 0x{:016X};",
            max_value.cast_unsigned()
        );
        self.clamp_signed(&raw, &min_reg, &max_reg)
    }

    fn saturate_narrow_unsigned(
        &mut self,
        bits: u32,
        add: bool,
        left: &str,
        right: &str,
    ) -> String {
        if add {
            let raw = self.new_rd();
            let _ = writeln!(self.out, "    add.u64 {raw}, {left}, {right};");
            let max_reg = self.new_rd();
            let max_value = (1_u64 << bits) - 1;
            let _ = writeln!(self.out, "    mov.b64 {max_reg}, 0x{max_value:016X};");
            let pred = self.new_p();
            let out = self.new_rd();
            let _ = writeln!(self.out, "    setp.gt.u64 {pred}, {raw}, {max_reg};");
            let _ = writeln!(self.out, "    selp.b64 {out}, {max_reg}, {raw}, {pred};");
            return out;
        }
        let pred = self.new_p();
        let diff = self.new_rd();
        let zero = self.new_rd();
        let out = self.new_rd();
        let _ = writeln!(self.out, "    setp.lt.u64 {pred}, {left}, {right};");
        let _ = writeln!(self.out, "    sub.u64 {diff}, {left}, {right};");
        let _ = writeln!(self.out, "    mov.b64 {zero}, 0;");
        let _ = writeln!(self.out, "    selp.b64 {out}, {zero}, {diff}, {pred};");
        out
    }

    fn clamp_signed(&mut self, raw: &str, min_reg: &str, max_reg: &str) -> String {
        let high_pred = self.new_p();
        let first = self.new_rd();
        let low_pred = self.new_p();
        let out = self.new_rd();
        let _ = writeln!(self.out, "    setp.gt.s64 {high_pred}, {raw}, {max_reg};");
        let _ = writeln!(
            self.out,
            "    selp.b64 {first}, {max_reg}, {raw}, {high_pred};"
        );
        let _ = writeln!(self.out, "    setp.lt.s64 {low_pred}, {first}, {min_reg};");
        let _ = writeln!(
            self.out,
            "    selp.b64 {out}, {min_reg}, {first}, {low_pred};"
        );
        out
    }

    fn emit_saturate_wide(&mut self, signed: bool, add: bool, lhs: &str, rhs: &str, result: &str) {
        if !signed {
            self.saturate_wide_unsigned(add, lhs, rhs, result);
            return;
        }
        let raw = self.new_rd();
        let op = if add { "add.s64" } else { "sub.s64" };
        let _ = writeln!(self.out, "    {op} {raw}, {lhs}, {rhs};");
        let first = self.new_rd();
        let second = self.new_rd();
        if add {
            let _ = writeln!(self.out, "    xor.b64 {first}, {lhs}, {raw};");
            let _ = writeln!(self.out, "    xor.b64 {second}, {rhs}, {raw};");
        } else {
            let _ = writeln!(self.out, "    xor.b64 {first}, {lhs}, {rhs};");
            let _ = writeln!(self.out, "    xor.b64 {second}, {lhs}, {raw};");
        }
        let mixed = self.new_rd();
        let _ = writeln!(self.out, "    and.b64 {mixed}, {first}, {second};");
        let over = self.new_p();
        let _ = writeln!(self.out, "    setp.lt.s64 {over}, {mixed}, 0;");
        let negative = self.new_p();
        let _ = writeln!(self.out, "    setp.lt.s64 {negative}, {lhs}, 0;");
        let min_reg = self.new_rd();
        let max_reg = self.new_rd();
        let sat = self.new_rd();
        let _ = writeln!(self.out, "    mov.b64 {min_reg}, 0x8000000000000000;");
        let _ = writeln!(self.out, "    mov.b64 {max_reg}, 0x7FFFFFFFFFFFFFFF;");
        let _ = writeln!(
            self.out,
            "    selp.b64 {sat}, {min_reg}, {max_reg}, {negative};"
        );
        let _ = writeln!(self.out, "    selp.b64 {result}, {sat}, {raw}, {over};");
    }

    fn saturate_wide_unsigned(&mut self, add: bool, lhs: &str, rhs: &str, result: &str) {
        if add {
            let raw = self.new_rd();
            let over = self.new_p();
            let max_reg = self.new_rd();
            let _ = writeln!(self.out, "    add.u64 {raw}, {lhs}, {rhs};");
            let _ = writeln!(self.out, "    setp.lt.u64 {over}, {raw}, {lhs};");
            let _ = writeln!(self.out, "    mov.b64 {max_reg}, 0xFFFFFFFFFFFFFFFF;");
            let _ = writeln!(self.out, "    selp.b64 {result}, {max_reg}, {raw}, {over};");
            return;
        }
        let under = self.new_p();
        let diff = self.new_rd();
        let zero = self.new_rd();
        let _ = writeln!(self.out, "    setp.lt.u64 {under}, {lhs}, {rhs};");
        let _ = writeln!(self.out, "    sub.u64 {diff}, {lhs}, {rhs};");
        let _ = writeln!(self.out, "    mov.b64 {zero}, 0;");
        let _ = writeln!(self.out, "    selp.b64 {result}, {zero}, {diff}, {under};");
    }
}

fn signed_kind(kind: IntKind) -> bool {
    matches!(
        kind,
        IntKind::I8 | IntKind::I16 | IntKind::I32 | IntKind::I64
    )
}
