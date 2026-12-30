use crate::error::BackendError;
use crate::ptx::types::is_64;
use crate::ptx::uni::Uni;
use crate::ptx::uni_prep::emit_narrow_normalize;
use bpc_mir::{MirConst, MirVReg};
use bpc_typecheck::Ty;
use std::fmt::Write;

impl Uni<'_> {
    pub fn emit_const(&mut self, dest: MirVReg, value: &MirConst) -> Result<(), BackendError> {
        let ty = self.vty(dest);
        let target = self.reg_of(dest);
        match value {
            MirConst::Int(bits) => {
                if matches!(ty, Ty::F32 | Ty::F64) {
                    if matches!(ty, Ty::F32) {
                        let _ = writeln!(
                            self.out,
                            "    mov.f32 {target}, 0f{:08X};",
                            u32::try_from(*bits).unwrap_or(0)
                        );
                    } else {
                        let _ = writeln!(self.out, "    mov.f64 {target}, 0d{bits:016X};");
                    }
                } else if matches!(ty, Ty::Bool) {
                    let _ = writeln!(self.out, "    mov.b32 {target}, {};", u32::from(*bits != 0));
                } else if is_64(&ty) {
                    let _ = writeln!(self.out, "    mov.b64 {target}, 0x{bits:016X};");
                } else {
                    let _ = writeln!(
                        self.out,
                        "    mov.b32 {target}, 0x{:08X};",
                        u32::try_from(*bits).unwrap_or(0)
                    );
                    emit_narrow_normalize(&mut self.out, &ty, &target);
                }
            }
            MirConst::Float(text) => self.emit_float_const(&ty, &target, text)?,
            MirConst::Null => {
                let _ = writeln!(self.out, "    mov.b64 {target}, 0;");
            }
            other => {
                return Err(BackendError::new(format!(
                    "kernel `{}`: unsupported constant {other:?} in PTX",
                    self.function.name
                )));
            }
        }
        Ok(())
    }

    fn emit_float_const(&mut self, ty: &Ty, target: &str, text: &str) -> Result<(), BackendError> {
        let clean = text.trim().replace('_', "");
        match ty {
            Ty::F64 => {
                let value: f64 = clean
                    .parse()
                    .map_err(|_| BackendError::new(format!("invalid f64 constant `{text}`")))?;
                let _ = writeln!(
                    self.out,
                    "    mov.f64 {target}, 0d{:016X};",
                    value.to_bits()
                );
            }
            Ty::F32 => {
                let value: f32 = clean
                    .parse()
                    .map_err(|_| BackendError::new(format!("invalid f32 constant `{text}`")))?;
                let _ = writeln!(self.out, "    mov.f32 {target}, 0f{:08X};", value.to_bits());
            }
            _ => {
                let value: f32 = clean
                    .parse()
                    .map_err(|_| BackendError::new(format!("invalid float constant `{text}`")))?;
                if is_64(ty) {
                    let wide = u64::from(value.to_bits());
                    let _ = writeln!(self.out, "    mov.b64 {target}, 0x{wide:016X};");
                } else {
                    let _ = writeln!(self.out, "    mov.b32 {target}, 0x{:08X};", value.to_bits());
                }
            }
        }
        Ok(())
    }
}
