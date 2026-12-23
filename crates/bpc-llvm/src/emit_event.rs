use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use crate::support::I64;
use bpc_mir::MirVReg;

const READ_EVENT_DECL: &str = "declare i64 @bpc_c_read_event(ptr, i64)";

impl FnEmitter<'_> {
    pub fn emit_read_event(
        &mut self,
        dest: MirVReg,
        events: &[String],
    ) -> Result<(), LlvmError> {
        self.module
            .require_extern("bpc_c_read_event", READ_EVENT_DECL);
        let (table, count) = if events.is_empty() {
            ("null".to_owned(), 0_i64)
        } else {
            let refs: Vec<String> = events
                .iter()
                .map(|event| self.module.intern_string(event))
                .collect();
            let id = self.module.global_defs.len();
            let name = format!("@bpc_ev{id}");
            let count = i64::try_from(refs.len()).unwrap_or(0);
            let values: Vec<String> = refs
                .iter()
                .map(|reference| format!("ptr {reference}"))
                .collect();
            self.module.global_defs.push(format!(
                "{name} = private unnamed_addr constant [{} x ptr] [{}], align 8",
                refs.len(),
                values.join(", ")
            ));
            (name, count)
        };
        let result = self.fresh();
        self.push(format!(
            "  {result} = call i64 @bpc_c_read_event(ptr {table}, i64 {count})"
        ));
        self.store_reg_typed(dest, result, I64);
        Ok(())
    }
}
