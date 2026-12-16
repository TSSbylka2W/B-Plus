use crate::abi::Abi;
use crate::error::BackendError;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};
use bpc_mir::{MirBlock, MirBlockId, MirFunction, MirInstr, MirTerminator, MirVReg};
use bpc_typecheck::Ty;

pub struct Emitter<'a> {
    pub(super) asm: &'a mut Assembler,
    pub(super) layout: &'a mut Layout,
    function: &'a MirFunction,
    pub(super) slots: Vec<i32>,
    pub(super) abi: Abi,
    frame: i32,
}

impl<'a> Emitter<'a> {
    pub fn new(
        asm: &'a mut Assembler,
        layout: &'a mut Layout,
        function: &'a MirFunction,
        abi: Abi,
    ) -> Result<Self, BackendError> {
        let mut cursor = function
            .vregs
            .len()
            .checked_mul(8)
            .ok_or_else(|| BackendError::new("frame is too large"))?;
        let mut slots = Vec::with_capacity(function.slots.len());
        for slot in &function.slots {
            let words = usize::try_from(slot.words).unwrap_or(0);
            cursor = cursor
                .checked_add(words.saturating_mul(8))
                .ok_or_else(|| BackendError::new("frame is too large"))?;
            slots.push(negative(cursor)?);
        }
        let frame = i32::try_from(cursor.saturating_add(15) & !15)
            .map_err(|_| BackendError::new("frame is too large"))?;
        Ok(Self {
            asm,
            layout,
            function,
            slots,
            abi,
            frame,
        })
    }

    pub fn emit(&mut self) -> Result<(), BackendError> {
        let blocks = self.function.blocks.clone();
        let labels: Vec<usize> = blocks.iter().map(|_| self.asm.label()).collect();
        let epilogue = self.asm.label();
        self.prologue()?;
        let entry = block_label(&labels, self.function.entry)
            .map_err(|_| BackendError::new("missing entry block"))?;
        self.asm.jump(entry);
        for (index, block) in blocks.iter().enumerate() {
            if let Some(label) = labels.get(index) {
                self.asm.bind(*label);
            }
            for instr in &block.instrs {
                self.emit_instr(instr)?;
            }
            self.terminator(block, &labels, epilogue)?;
        }
        self.asm.bind(epilogue);
        self.asm.leave();
        self.asm.ret();
        Ok(())
    }

    fn vreg_ty(&self, reg: MirVReg) -> Ty {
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

    fn emit_instr(&mut self, instr: &MirInstr) -> Result<(), BackendError> {
        match instr {
            MirInstr::Const { dest, value } => self.emit_const(*dest, value),
            MirInstr::Copy { dest, source } => {
                self.load(*source)?;
                self.store(*dest)
            }
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => {
                let ty = self.vreg_ty(*left);
                self.load(*left)?;
                self.load_into(*right, Reg::Rcx)?;
                self.emit_binary(*op, &ty)?;
                self.store(*dest)
            }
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
            MirInstr::Load { dest, address } => {
                self.load(*address)?;
                self.asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rax, 0));
                self.store(*dest)
            }
            MirInstr::Store { address, value } => {
                self.load_into(*address, Reg::R10)?;
                self.load(*value)?;
                self.asm.mov_mem_reg(Mem::new(Reg::R10, 0), Reg::Rax);
                Ok(())
            }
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
    ) -> Result<(), BackendError> {
        let Some(terminator) = &block.terminator else {
            return Err(BackendError::new("MIR block has no terminator"));
        };
        match terminator {
            MirTerminator::Goto(target) => {
                let target = block_label(labels, *target)?;
                self.asm.jump(target);
            }
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                self.load(*condition)?;
                self.asm.test(Reg::Rax, Reg::Rax);
                let then_label = block_label(labels, *then_block)?;
                let else_label = block_label(labels, *else_block)?;
                self.asm.jump_if(Cond::NotEqual, then_label);
                self.asm.jump(else_label);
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

fn block_label(labels: &[usize], id: MirBlockId) -> Result<usize, BackendError> {
    labels
        .get(id.index())
        .copied()
        .ok_or_else(|| BackendError::new(format!("missing MIR block {}", id.index())))
}

fn negative(value: usize) -> Result<i32, BackendError> {
    i32::try_from(value)
        .ok()
        .and_then(i32::checked_neg)
        .ok_or_else(|| BackendError::new("frame offset overflow"))
}
