use crate::emit_fn::FnEmitter;
use crate::emit_vector_simd::VectorShape;
use crate::support::{DOUBLE, I64};
use bpc_mir::MirVReg;
use bpc_typecheck::VectorElement;

impl FnEmitter<'_> {
    pub(crate) fn emit_movemask(&mut self, dest: MirVReg, left: MirVReg, shape: VectorShape) {
        let vector = shape.vector();
        let lanes = shape.lanes;
        let lane = shape.lane;
        let element = shape.element;
        let ptr = self.load_ptr(left);
        let alias = self.alias_metadata(left);
        let align = shape.align();
        let source = self.fresh();
        self.push(format!(
            "  {source} = load {vector}, ptr {ptr}, align {align}{alias}"
        ));
        let bits = element.size().saturating_mul(8);
        let int_lane = if element.is_float() {
            if bits == 32 { "i32" } else { "i64" }
        } else {
            lane
        };
        let mut mask = "0".to_owned();
        for index in 0..lanes {
            let extracted = self.fresh();
            self.push(format!(
                "  {extracted} = extractelement {vector} {source}, i32 {index}"
            ));
            let raw = if element.is_float() {
                let cast = self.fresh();
                self.push(format!(
                    "  {cast} = bitcast {lane} {extracted} to {int_lane}"
                ));
                cast
            } else {
                extracted
            };
            let sign = self.fresh();
            self.push(format!(
                "  {sign} = lshr {int_lane} {raw}, {}",
                bits.saturating_sub(1)
            ));
            let bit = if bits == 64 {
                sign
            } else {
                let widened = self.fresh();
                self.push(format!("  {widened} = zext {int_lane} {sign} to i64"));
                widened
            };
            let positioned = self.fresh();
            self.push(format!("  {positioned} = shl i64 {bit}, {index}"));
            let joined = self.fresh();
            self.push(format!("  {joined} = or i64 {mask}, {positioned}"));
            mask = joined;
        }
        self.store_reg_typed(dest, mask, I64);
    }

    pub(crate) fn emit_reduce_max(&mut self, dest: MirVReg, left: MirVReg, shape: VectorShape) {
        let vector = shape.vector();
        let lanes = shape.lanes;
        let lane = shape.lane;
        let element = shape.element;
        let ptr = self.load_ptr(left);
        let alias = self.alias_metadata(left);
        let align = shape.align();
        let source = self.fresh();
        self.push(format!(
            "  {source} = load {vector}, ptr {ptr}, align {align}{alias}"
        ));
        let mut best = self.fresh();
        self.push(format!(
            "  {best} = extractelement {vector} {source}, i32 0"
        ));
        let predicate = if element.is_float() {
            "fcmp ogt"
        } else if element.int_kind().is_some_and(|kind| kind.is_signed()) {
            "icmp sgt"
        } else {
            "icmp ugt"
        };
        for index in 1..lanes {
            let current = self.fresh();
            self.push(format!(
                "  {current} = extractelement {vector} {source}, i32 {index}"
            ));
            let greater = self.fresh();
            self.push(format!(
                "  {greater} = {predicate} {lane} {current}, {best}"
            ));
            let selected = self.fresh();
            self.push(format!(
                "  {selected} = select i1 {greater}, {lane} {current}, {lane} {best}"
            ));
            best = selected;
        }
        self.store_reduced(dest, &best, shape);
    }

    fn store_reduced(&mut self, dest: MirVReg, value: &str, shape: VectorShape) {
        let lane = shape.lane;
        match shape.element {
            VectorElement::F32 => {
                let widened = self.fresh();
                self.push(format!("  {widened} = fpext float {value} to double"));
                self.store_reg_typed(dest, widened, DOUBLE);
            }
            VectorElement::F64 => {
                self.store_reg_typed(dest, value.to_owned(), DOUBLE);
            }
            VectorElement::Int(kind) => {
                if kind.size() == 8 {
                    self.store_reg_typed(dest, value.to_owned(), I64);
                } else {
                    let extended = self.fresh();
                    let op = if kind.is_signed() { "sext" } else { "zext" };
                    self.push(format!("  {extended} = {op} {lane} {value} to i64"));
                    self.store_reg_typed(dest, extended, I64);
                }
            }
        }
    }
}
