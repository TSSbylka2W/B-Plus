use crate::emit_fn::FnEmitter;
use crate::support::{DOUBLE, I64, PTR, pointer_type};
use bpc_mir::MirVReg;
use bpc_typecheck::Ty;

impl FnEmitter<'_> {
    pub fn emit_cast(&mut self, dest: MirVReg, operand: MirVReg, target: &Ty) {
        if matches!(target, Ty::F32 | Ty::F64) {
            let value = self.load_double(operand);
            self.store_reg_typed(dest, value, DOUBLE);
            return;
        }
        if matches!(target, Ty::Bool) {
            self.cast_to_bool(dest, operand);
            return;
        }
        if let Ty::Int(kind) = target {
            let value = self.load_i64(operand);
            let truncated = self.truncate_integer(value, *kind);
            self.store_reg_typed(dest, truncated, I64);
            return;
        }
        if pointer_type(target) {
            let value = self.load_ptr(operand);
            self.store_reg_typed(dest, value, PTR);
            return;
        }
        if matches!(target, Ty::Void) {
            self.push(format!("  store i64 0, ptr %v{}, align 8", dest.index()));
            return;
        }
        let source_type = self.vtype(operand);
        let value = self.load_reg(operand);
        self.store_reg_typed(dest, value, source_type);
    }

    fn cast_to_bool(&mut self, dest: MirVReg, operand: MirVReg) {
        let source_type = self.vtype(operand);
        let flag = if source_type == DOUBLE {
            let value = self.load_double(operand);
            let less = self.fresh();
            let greater = self.fresh();
            self.push(format!("  {less} = fcmp olt double {value}, 0.000000e+00"));
            self.push(format!(
                "  {greater} = fcmp ogt double {value}, 0.000000e+00"
            ));
            let combined = self.fresh();
            self.push(format!("  {combined} = or i1 {less}, {greater}"));
            combined
        } else {
            let value = self.load_i64(operand);
            let nonzero = self.fresh();
            self.push(format!("  {nonzero} = icmp ne i64 {value}, 0"));
            nonzero
        };
        let result = self.fresh();
        self.push(format!("  {result} = zext i1 {flag} to i64"));
        self.store_reg_typed(dest, result, I64);
    }

    fn truncate_integer(&mut self, value: String, kind: bpc_typecheck::IntKind) -> String {
        let bits = kind.bits();
        if bits >= 64 {
            return value;
        }
        if kind.is_signed() {
            let width = bits.to_string();
            let low = self.fresh();
            self.push(format!("  {low} = trunc i64 {value} to i{width}"));
            let wide = self.fresh();
            self.push(format!("  {wide} = sext i{width} {low} to i64"));
            return wide;
        }
        let mask = if bits == 32 {
            i64::from(u32::MAX)
        } else if bits == 16 {
            i64::from(u16::MAX)
        } else {
            i64::from(u8::MAX)
        };
        let masked = self.fresh();
        self.push(format!("  {masked} = and i64 {value}, {mask}"));
        masked
    }
}
