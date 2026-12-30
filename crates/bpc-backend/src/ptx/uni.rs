use crate::error::BackendError;
use crate::gpu_fma::FmaPlan;
use crate::gpu_inline::{func_targets, inline_for_kernel};
use crate::ptx::types::{reg, vreg_ty};
use crate::ptx::uni_prep::{
    Space, compute_spaces, emit_narrow_normalize, global_symbol, param_decl, param_load,
};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirFunction, MirInstr, MirProgram, MirVReg};
use bpc_typecheck::Ty;
use std::collections::HashMap;
use std::fmt::Write;

pub struct Uni<'a> {
    pub program: &'a MirProgram,
    pub function: MirFunction,
    pub builtins: HashMap<FunctionId, BuiltinFunction>,
    pub targets: Vec<Option<FunctionId>>,
    pub out: String,
    pub label_next: usize,
    pub r_next: usize,
    pub rd_next: usize,
    pub f_next: usize,
    pub fd_next: usize,
    pub p_next: usize,
    pub spaces: HashMap<usize, Space>,
    pub uses_shared: bool,
    pub fma: FmaPlan,
}

pub fn emit_function(program: &MirProgram, function: &MirFunction) -> Result<String, BackendError> {
    let inlined = inline_for_kernel(program, function)?;
    let builtins: HashMap<FunctionId, BuiltinFunction> = program.builtins.iter().copied().collect();
    let targets = func_targets(&inlined);
    let spaces = compute_spaces(&inlined, &targets, &builtins);
    let uses_shared = spaces.values().any(|space| *space == Space::Shared);
    let fma = FmaPlan::build(&inlined);
    let count = inlined.vregs.len().saturating_add(2);
    let mut emitter = Uni {
        program,
        function: inlined,
        builtins,
        targets,
        out: String::new(),
        label_next: 0,
        r_next: count,
        rd_next: count,
        f_next: count,
        fd_next: count,
        p_next: 1,
        spaces,
        uses_shared,
        fma,
    };
    emitter.emit_entry()
}

impl Uni<'_> {
    pub fn vty(&self, vreg: MirVReg) -> Ty {
        vreg_ty(&self.function, vreg)
    }

    pub fn reg_of(&self, vreg: MirVReg) -> String {
        reg(&self.vty(vreg), vreg.index())
    }

    pub fn new_r(&mut self) -> String {
        let index = self.r_next;
        self.r_next = self.r_next.saturating_add(1);
        format!("%r{index}")
    }

    pub fn new_rd(&mut self) -> String {
        let index = self.rd_next;
        self.rd_next = self.rd_next.saturating_add(1);
        format!("%rd{index}")
    }

    pub fn new_f(&mut self) -> String {
        let index = self.f_next;
        self.f_next = self.f_next.saturating_add(1);
        format!("%f{index}")
    }

    pub fn new_fd(&mut self) -> String {
        let index = self.fd_next;
        self.fd_next = self.fd_next.saturating_add(1);
        format!("%fd{index}")
    }

    pub fn new_p(&mut self) -> String {
        let index = self.p_next;
        self.p_next = self.p_next.saturating_add(1);
        format!("%p{index}")
    }

    pub fn new_label(&mut self, prefix: &str) -> String {
        let index = self.label_next;
        self.label_next = self.label_next.saturating_add(1);
        format!("L_{prefix}_{index}")
    }

    pub fn space_of(&self, vreg: MirVReg) -> Space {
        self.spaces
            .get(&vreg.index())
            .copied()
            .unwrap_or(Space::Global)
    }

    pub fn builtin_of(&self, callee: MirVReg) -> Option<BuiltinFunction> {
        let target = self.targets.get(callee.index()).copied().flatten()?;
        self.builtins.get(&target).copied()
    }

    fn emit_entry(&mut self) -> Result<String, BackendError> {
        self.emit_body()?;
        let mut text = String::new();
        self.emit_globals(&mut text);
        let params: Vec<String> = self
            .function
            .params
            .iter()
            .enumerate()
            .map(|(index, param)| param_decl(&self.vty(*param), index))
            .collect();
        let _ = writeln!(
            text,
            ".visible .entry {}({}) {{",
            self.function.name,
            params.join(", ")
        );
        for (index, slot) in self.function.slots.iter().enumerate() {
            let align = slot.align.max(4);
            let _ = writeln!(
                text,
                "    .local .align {align} .b8 __slot{index}[{}];",
                slot.bytes
            );
        }
        if self.uses_shared {
            text.push_str("    .shared .align 16 .b8 __gpubuf[16384];\n");
        }
        let _ = writeln!(
            text,
            "    .reg .pred %p<{}>;\n    .reg .b32 %r<{}>;\n    .reg .b64 %rd<{}>;\n    .reg .f32 %f<{}>;\n    .reg .f64 %fd<{}>;",
            self.p_next, self.r_next, self.rd_next, self.f_next, self.fd_next
        );
        for (index, param) in self.function.params.iter().enumerate() {
            let ty = self.vty(*param);
            let target = self.reg_of(*param);
            text.push_str(&param_load(&ty, index, &target));
            emit_narrow_normalize(&mut text, &ty, &target);
        }
        text.push_str(&self.out);
        text.push_str("}\n");
        Ok(text)
    }

    fn emit_globals(&self, text: &mut String) {
        let mut seen = std::collections::BTreeSet::new();
        for block in &self.function.blocks {
            for instr in &block.instrs {
                if let MirInstr::GlobalAddr { global, .. } = instr
                    && seen.insert(global.index())
                    && let Some(item) = self.program.globals.get(global.index())
                {
                    let align = item.align.max(1);
                    let _ = writeln!(
                        text,
                        ".global .align {align} .b8 {}[{}];",
                        global_symbol(&self.function.name, global.index()),
                        item.bytes.max(1)
                    );
                }
            }
        }
    }
}
