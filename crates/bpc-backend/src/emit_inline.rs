use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{AluOp, Cond, Mem, Reg};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::MirVReg;

impl Emitter<'_> {
    pub(super) fn set_func_target(&mut self, reg: MirVReg, target: Option<FunctionId>) {
        if let Some(slot) = self.func_targets.get_mut(reg.index()) {
            *slot = target;
        }
    }

    pub(super) fn builtin_target(&self, callee: MirVReg) -> Option<BuiltinFunction> {
        let target = self.func_targets.get(callee.index()).copied().flatten()?;
        self.builtins
            .iter()
            .find(|(id, _)| *id == target)
            .map(|(_, kind)| *kind)
    }

    pub(super) fn emit_inline_builtin(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
        kind: BuiltinFunction,
    ) -> Result<bool, BackendError> {
        let Some(dest) = dest else {
            return Ok(false);
        };
        match kind {
            BuiltinFunction::MemReadI64 if args.len() == 2 => {
                self.inline_load(dest, args, true)?;
                Ok(true)
            }
            BuiltinFunction::MemReadU8 if args.len() == 2 => {
                self.inline_load(dest, args, false)?;
                Ok(true)
            }
            BuiltinFunction::MemWriteI64 if args.len() == 3 => {
                self.inline_store(dest, args, true)?;
                Ok(true)
            }
            BuiltinFunction::MemWriteU8 if args.len() == 3 => {
                self.inline_store(dest, args, false)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn inline_load(
        &mut self,
        dest: MirVReg,
        args: &[MirVReg],
        wide: bool,
    ) -> Result<(), BackendError> {
        let ptr = args[0];
        let offset = args[1];
        if let Some(value) = self.known_const(offset)
            && value >= 0
            && let Ok(disp) = i32::try_from(value)
        {
            self.load_into(ptr, Reg::R10)?;
            self.load_memory(Reg::R10, disp, wide);
            return self.store(dest);
        }
        if self.offset_nonneg(offset) {
            self.load_into(ptr, Reg::R10)?;
            self.load_into(offset, Reg::R11)?;
            self.asm.alu_reg(AluOp::Add, Reg::R10, Reg::R11);
            self.load_memory(Reg::R10, 0, wide);
            return self.store(dest);
        }
        self.load_into(ptr, Reg::R10)?;
        self.load_into(offset, Reg::R11)?;
        self.asm.test(Reg::R11, Reg::R11);
        let fail = self.asm.label();
        let done = self.asm.label();
        self.asm.jump_if(Cond::Less, fail);
        self.asm.alu_reg(AluOp::Add, Reg::R10, Reg::R11);
        self.load_memory(Reg::R10, 0, wide);
        self.asm.jump(done);
        self.asm.bind(fail);
        self.asm.mov_imm64(Reg::Rax, u64::MAX);
        self.asm.bind(done);
        self.store(dest)
    }

    fn offset_nonneg(&self, offset: MirVReg) -> bool {
        self.nonneg.get(offset.index()).copied().unwrap_or(false)
    }

    fn load_memory(&mut self, base: Reg, disp: i32, wide: bool) {
        let mem = Mem::new(base, disp);
        if wide {
            self.asm.mov_reg_mem(Reg::Rax, mem);
        } else {
            self.asm.movzx8_mem(Reg::Rax, mem);
        }
    }

    fn inline_store(
        &mut self,
        dest: MirVReg,
        args: &[MirVReg],
        wide: bool,
    ) -> Result<(), BackendError> {
        let ptr = args[0];
        let offset = args[1];
        let value = args[2];
        self.load_into(ptr, Reg::R10)?;
        if let Some(amount) = self.known_const(offset)
            && amount >= 0
            && let Ok(disp) = i32::try_from(amount)
        {
            self.load(value)?;
            self.store_memory(Reg::R10, disp, wide);
            self.asm.mov_imm64(Reg::Rax, 0);
            return self.store(dest);
        }
        if self.offset_nonneg(offset) {
            self.load_into(offset, Reg::R11)?;
            self.asm.alu_reg(AluOp::Add, Reg::R10, Reg::R11);
            self.load(value)?;
            self.store_memory(Reg::R10, 0, wide);
            self.asm.mov_imm64(Reg::Rax, 0);
            return self.store(dest);
        }
        self.load_into(offset, Reg::R11)?;
        self.asm.test(Reg::R11, Reg::R11);
        let fail = self.asm.label();
        let done = self.asm.label();
        self.asm.jump_if(Cond::Less, fail);
        self.asm.alu_reg(AluOp::Add, Reg::R10, Reg::R11);
        self.load(value)?;
        self.store_memory(Reg::R10, 0, wide);
        self.asm.mov_imm64(Reg::Rax, 0);
        self.asm.jump(done);
        self.asm.bind(fail);
        self.asm.mov_imm64(Reg::Rax, u64::MAX);
        self.asm.bind(done);
        self.store(dest)
    }

    fn store_memory(&mut self, base: Reg, disp: i32, wide: bool) {
        let mem = Mem::new(base, disp);
        if wide {
            self.asm.mov_mem_reg(mem, Reg::Rax);
        } else {
            self.asm.mov_mem_reg8(mem, Reg::Rax);
        }
    }
}
