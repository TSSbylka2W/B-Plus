use crate::emit_fn::FnEmitter;
use crate::support::VOID;

impl FnEmitter<'_> {
    pub fn emit_select(
        &mut self,
        dest: bpc_mir::MirVReg,
        condition: bpc_mir::MirVReg,
        then_value: bpc_mir::MirVReg,
        else_value: bpc_mir::MirVReg,
    ) {
        if self.vtype(dest) == VOID {
            return;
        }
        let condition_value = self.load_i64(condition);
        let flag = self.fresh();
        self.push(format!("  {flag} = icmp ne i64 {condition_value}, 0"));
        if let Some(info) = self.function.vregs.get(dest.index())
            && info.ty.is_vector()
        {
            if let Ok((lane, lanes, _)) = crate::emit_vector::lane_text(&info.ty) {
                self.emit_vector_select(dest, &flag, lanes, lane, then_value, else_value);
            }
            return;
        }
        let dest_ty = self.vtype(dest);
        let then_raw = self.load_reg(then_value);
        let then_from = self.vtype(then_value);
        let then_converted = self.coerce(then_raw, then_from, dest_ty);
        let else_raw = self.load_reg(else_value);
        let else_from = self.vtype(else_value);
        let else_converted = self.coerce(else_raw, else_from, dest_ty);
        let result = self.fresh();
        self.push(format!(
            "  {result} = select i1 {flag}, {dest_ty} {then_converted}, {dest_ty} {else_converted}"
        ));
        self.store_reg(dest, &result);
    }

    fn emit_vector_select(
        &mut self,
        dest: bpc_mir::MirVReg,
        flag: &str,
        lanes: u32,
        lane: &str,
        then_value: bpc_mir::MirVReg,
        else_value: bpc_mir::MirVReg,
    ) {
        let vector = format!("<{lanes} x {lane}>");
        let mask_lanes: Vec<String> = (0..lanes).map(|_| format!("i1 {flag}")).collect();
        let mask = format!("<{}>", mask_lanes.join(", "));
        let then_ptr = self.load_ptr(then_value);
        let then_alias = self.alias_metadata(then_value);
        let first = self.fresh();
        self.push(format!(
            "  {first} = load {vector}, ptr {then_ptr}, align 16{then_alias}"
        ));
        let else_ptr = self.load_ptr(else_value);
        let second = self.fresh();
        self.push(format!(
            "  {second} = load {vector}, ptr {else_ptr}, align 16"
        ));
        let result = self.fresh();
        self.push(format!(
            "  {result} = select <{lanes} x i1> {mask}, {vector} {first}, {vector} {second}"
        ));
        let dest_ptr = self.load_ptr(dest);
        self.push(format!(
            "  store {vector} {result}, ptr {dest_ptr}, align 16"
        ));
    }
}
