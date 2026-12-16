use crate::abi::Abi;
use crate::error::BackendError;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Reg};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator, MirVReg};
use bpc_typecheck::Ty;

pub struct Emitter<'a> {
    pub(super) asm: &'a mut Assembler,
    pub(super) layout: &'a mut Layout,
    function: &'a MirFunction,
    pub(super) slots: Vec<i32>,
    pub(super) abi: Abi,
    pub(super) consts: Vec<Option<i64>>,
    pub(super) func_targets: Vec<Option<FunctionId>>,
    pub(super) builtins: &'a [(FunctionId, BuiltinFunction)],
    pub(super) alloc_regs: Vec<Option<Reg>>,
    saved_regs: Vec<Reg>,
    frame: i32,
    frame_base: i32,
}

impl<'a> Emitter<'a> {
    pub fn new(
        asm: &'a mut Assembler,
        layout: &'a mut Layout,
        function: &'a MirFunction,
        abi: Abi,
        builtins: &'a [(FunctionId, BuiltinFunction)],
    ) -> Result<Self, BackendError> {
        let mut cursor = function
            .vregs
            .len()
            .checked_mul(8)
            .ok_or_else(|| BackendError::new("frame is too large"))?;
        let mut slots = Vec::with_capacity(function.slots.len());
        for slot in &function.slots {
            let bytes = usize::try_from(slot.bytes).unwrap_or(0).max(1);
            let align = usize::try_from(slot.align.max(1)).unwrap_or(1).max(1);
            let end = cursor
                .checked_add(bytes)
                .ok_or_else(|| BackendError::new("frame is too large"))?;
            cursor = crate::emit_util::align_up(end, align)
                .ok_or_else(|| BackendError::new("frame is too large"))?;
            slots.push(crate::emit_regs::negative(cursor)?);
        }
        let frame_base = crate::emit_util::align_up(cursor, 16)
            .ok_or_else(|| BackendError::new("frame is too large"))?;
        let allocation = crate::regalloc::allocate(function, abi.shadow);
        let (frame, frame_base) =
            crate::emit_regs::frame_sizes(frame_base, allocation.saved.len())?;
        let consts = vec![None; function.vregs.len()];
        let func_targets = vec![None; function.vregs.len()];
        Ok(Self {
            asm,
            layout,
            function,
            slots,
            abi,
            consts,
            func_targets,
            builtins,
            alloc_regs: allocation.regs,
            saved_regs: allocation.saved,
            frame,
            frame_base,
        })
    }

    pub fn emit(&mut self) -> Result<(), BackendError> {
        let blocks = self.function.blocks.clone();
        let labels: Vec<usize> = blocks.iter().map(|_| self.asm.label()).collect();
        let epilogue = self.asm.label();
        let plans = crate::emit_opt::plan(self.function);
        self.prologue()?;
        let entry = crate::emit_util::block_label(&labels, self.function.entry)
            .map_err(|_| BackendError::new("missing entry block"))?;
        self.asm.jump(entry);
        for (index, block) in blocks.iter().enumerate() {
            if let Some(label) = labels.get(index) {
                self.asm.bind(*label);
            }
            self.consts.fill(None);
            self.func_targets.fill(None);
            let plan = plans.get(index).copied().flatten();
            for (position, instr) in block.instrs.iter().enumerate() {
                if plan.is_some_and(|value| value.instr == position) {
                    continue;
                }
                self.emit_instr(instr)?;
            }
            self.terminator(block, &labels, epilogue, plan)?;
        }
        self.asm.bind(epilogue);
        crate::emit_regs::restore(self.asm, self.frame_base, &self.saved_regs)?;
        self.asm.leave();
        self.asm.ret();
        Ok(())
    }

    pub(super) fn vreg_ty(&self, reg: MirVReg) -> Ty {
        self.function
            .vregs
            .get(reg.index())
            .map_or(Ty::Any, |info| info.ty.clone())
    }

    fn prologue(&mut self) -> Result<(), BackendError> {
        self.asm.push(Reg::Rbp);
        self.asm.mov_reg(Reg::Rbp, Reg::Rsp);
        if self.frame > 0 {
            self.asm.alu_imm32(AluOp::Subtract, Reg::Rsp, self.frame);
        }
        crate::emit_regs::save(self.asm, self.frame_base, &self.saved_regs)?;
        let params = self.function.params.clone();
        for (index, param) in params.iter().enumerate() {
            if let Some(register) = self.abi.param_regs.get(index) {
                self.store_from(*param, *register)?;
            }
        }
        if let Some(sret) = self.function.sret
            && let Some(register) = self.abi.param_regs.get(params.len())
        {
            self.store_from(sret, *register)?;
        }
        Ok(())
    }

    pub(super) fn known_const(&self, reg: MirVReg) -> Option<i64> {
        self.consts.get(reg.index()).copied().flatten()
    }

    pub(super) fn set_const(&mut self, reg: MirVReg, value: Option<i64>) {
        if let Some(slot) = self.consts.get_mut(reg.index()) {
            *slot = value;
        }
    }

    fn emit_instr(&mut self, instr: &MirInstr) -> Result<(), BackendError> {
        self.emit_instr_raw(instr)?;
        if let Some(dest) = crate::emit_util::written_dest(instr) {
            if !matches!(instr, MirInstr::Const { .. } | MirInstr::Copy { .. }) {
                self.set_const(dest, None);
            }
            if let MirInstr::FuncAddr { function, .. } = instr {
                self.set_func_target(dest, Some(*function));
            } else {
                self.set_func_target(dest, None);
            }
        }
        Ok(())
    }

    fn emit_instr_raw(&mut self, instr: &MirInstr) -> Result<(), BackendError> {
        match instr {
            MirInstr::Const { dest, value } => {
                self.emit_const(*dest, value)?;
                let known = match value {
                    MirConst::Int(number) => Some(number.cast_signed()),
                    _ => None,
                };
                self.set_const(*dest, known);
                Ok(())
            }
            MirInstr::Copy { dest, source } => {
                self.load(*source)?;
                let known = self.known_const(*source);
                self.set_const(*dest, known);
                self.store(*dest)
            }
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => self.emit_binary_instr(*dest, *op, *left, *right),
            MirInstr::Unary { dest, op, operand } => {
                let ty = self.vreg_ty(*operand);
                self.load(*operand)?;
                self.emit_unary(*op, &ty);
                self.store(*dest)
            }
            MirInstr::Cast {
                dest,
                operand,
                target,
            } => {
                let source = self.vreg_ty(*operand);
                self.load(*operand)?;
                self.emit_cast(&source, target);
                self.store(*dest)
            }
            MirInstr::FuncAddr { dest, function } => self.emit_func_addr(*dest, *function),
            MirInstr::Call {
                dest,
                callee,
                args,
                sret,
            } => self.emit_call(*dest, *callee, args, *sret),
            MirInstr::SlotAddr { dest, slot } => self.emit_slot_addr(*dest, *slot),
            MirInstr::GlobalAddr { dest, global } => self.emit_global_addr(*dest, *global),
            MirInstr::Offset { dest, base, bytes } => {
                self.load(*base)?;
                self.add_constant(*bytes);
                self.store(*dest)
            }
            MirInstr::Index {
                dest,
                base,
                index,
                scale,
            } => {
                self.load(*base)?;
                self.load_into(*index, Reg::Rcx)?;
                if *scale != 1 {
                    self.asm.mov_imm64(Reg::Rdx, u64::from(*scale));
                    self.asm.imul(Reg::Rcx, Reg::Rdx);
                }
                self.asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rcx);
                self.store(*dest)
            }
            MirInstr::Load { dest, address, ty } => self.emit_load_typed(*dest, *address, ty),
            MirInstr::Store { address, value, ty } => self.emit_store_typed(*address, *value, ty),
            MirInstr::LoadBe {
                dest,
                address,
                kind,
            } => self.emit_load_be(*dest, *address, *kind),
            MirInstr::StoreBe {
                address,
                value,
                kind,
            } => self.emit_store_be(*address, *value, *kind),
            MirInstr::MemCopy {
                dest,
                source,
                bytes,
            } => self.emit_mem_copy(*dest, *source, *bytes),
            MirInstr::Zero { address, bytes } => self.emit_zero(*address, *bytes),
            MirInstr::Opaque { name, .. } => Err(BackendError::new(format!(
                "native backend does not support opaque operation `{name}`"
            ))),
            MirInstr::BoundsCheck { index, length } => self.emit_bounds_check(*index, *length),
            MirInstr::ReadEvent { dest, events } => {
                let (table, count) = self.layout.event_table(self.asm, events);
                self.asm.lea_rip(Reg::R10, table);
                self.asm.mov_imm64(Reg::R11, count);
                let read_event = self.layout.read_event();
                self.asm.call_label(read_event);
                self.store(*dest)
            }
        }
    }

    fn terminator(
        &mut self,
        block: &MirBlock,
        labels: &[usize],
        epilogue: usize,
        plan: Option<crate::emit_opt::BranchPlan>,
    ) -> Result<(), BackendError> {
        let Some(terminator) = &block.terminator else {
            return Err(BackendError::new("MIR block has no terminator"));
        };
        match terminator {
            MirTerminator::Goto(target) => {
                let target = crate::emit_util::block_label(labels, *target)?;
                self.asm.jump(target);
            }
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                let then_label = crate::emit_util::block_label(labels, *then_block)?;
                let else_label = crate::emit_util::block_label(labels, *else_block)?;
                if let Some(plan) = plan {
                    crate::emit_opt::emit_branch_plan(self, plan, then_label, else_label)?;
                } else {
                    self.load(*condition)?;
                    self.asm.test(Reg::Rax, Reg::Rax);
                    self.asm.jump_if(Cond::NotEqual, then_label);
                    self.asm.jump(else_label);
                }
            }
            MirTerminator::Return(value) => {
                if let Some(value) = value {
                    self.load(*value)?;
                } else {
                    self.asm.mov_imm64(Reg::Rax, 0);
                }
                self.asm.jump(epilogue);
            }
            MirTerminator::Unreachable => self.asm.ud2(),
        }
        Ok(())
    }
}
