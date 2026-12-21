use crate::abi::Abi;
use crate::error::BackendError;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Reg};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirConst, MirFunction, MirInstr, MirVReg};
use bpc_typecheck::Ty;

pub struct Emitter<'a> {
    pub(super) asm: &'a mut Assembler,
    pub(super) layout: &'a mut Layout,
    pub(super) function: &'a MirFunction,
    pub(super) slots: Vec<i32>,
    pub(super) abi: Abi,
    pub(super) consts: Vec<Option<i64>>,
    pub(super) static_consts: Vec<Option<i64>>,
    pub(super) func_targets: Vec<Option<FunctionId>>,
    pub(super) builtins: &'a [(FunctionId, BuiltinFunction)],
    pub(super) alloc_regs: Vec<Option<Reg>>,
    pub(super) addr_ok: Vec<bool>,
    pub(super) addr_desc: Vec<Option<crate::emit_addr::AddrDesc>>,
    pub(super) addr_deps: Vec<Vec<usize>>,
    pub(super) nonneg: Vec<bool>,
    pub(super) vec_avx: bool,
    pub(super) vec_cache: Vec<(i32, crate::x64::Xmm)>,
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
        let frame = if abi.shadow {
            frame
                .checked_add(32)
                .ok_or_else(|| BackendError::new("frame is too large"))?
        } else {
            frame
        };
        let consts = vec![None; function.vregs.len()];
        let static_consts = crate::emit_consts::single_def_consts(function);
        let func_targets = vec![None; function.vregs.len()];
        let addr_ok = crate::emit_addr::eligible(function);
        let addr_desc = vec![None; function.vregs.len()];
        let addr_deps = vec![Vec::new(); function.vregs.len()];
        Ok(Self {
            asm,
            layout,
            function,
            slots,
            abi,
            consts,
            static_consts,
            func_targets,
            builtins,
            alloc_regs: allocation.regs,
            addr_ok,
            addr_desc,
            addr_deps,
            nonneg: Vec::new(),
            vec_avx: false,
            vec_cache: Vec::new(),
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
        let func_skips = crate::emit_opt::dead_func_addrs(self.function);
        let nonneg_positions = bpc_mir::nonnegative_positions(self.function);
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
            self.reset_addrs();
            let plan = plans.get(index).copied().flatten();
            let func_skips_row = func_skips.get(index).map_or(&[][..], Vec::as_slice);
            if crate::emit_vector::block_has_wide_vector(block) {
                self.emit_vector_block(index, block, plan, func_skips_row, &nonneg_positions)?;
            } else {
                self.reset_vectors(false);
                self.emit_block_body(index, block, plan, func_skips_row, &nonneg_positions)?;
            }
            self.terminator(
                block,
                &labels,
                epilogue,
                plan,
                labels.get(index + 1).copied(),
            )?;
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
        crate::emit_regs::probe(self.asm, self.frame);
        crate::emit_regs::save(self.asm, self.frame_base, &self.saved_regs)?;
        self.emit_params()
    }

    pub(super) fn known_const(&self, reg: MirVReg) -> Option<i64> {
        self.consts
            .get(reg.index())
            .copied()
            .flatten()
            .or_else(|| self.static_consts.get(reg.index()).copied().flatten())
    }

    pub(super) fn set_const(&mut self, reg: MirVReg, value: Option<i64>) {
        if let Some(slot) = self.consts.get_mut(reg.index()) {
            *slot = value;
        }
    }

    pub(super) fn emit_instr(&mut self, instr: &MirInstr) -> Result<(), BackendError> {
        if let Some(dest) = crate::emit_util::written_dest(instr) {
            self.invalidate_addr(dest);
        }
        if self.vec_clobbers(instr) {
            self.clear_vec_cache();
        }
        self.emit_instr_raw(instr)?;
        if matches!(instr, MirInstr::MemCopy { .. }) {
            self.clear_vec_cache();
        }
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
        if let Some(result) = self.emit_address_instr(instr) {
            return result;
        }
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
            MirInstr::Copy { dest, source } => self.emit_copy_value(*dest, *source),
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
                if crate::emit_expr::is_noop_cast(&source, target) {
                    return self.emit_copy_value(*dest, *operand);
                }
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
            } => {
                if self.vec_avx {
                    self.asm.vzeroupper();
                }
                self.emit_call(*dest, *callee, args, *sret)
            }
            MirInstr::SlotAddr { dest, slot } => self.emit_slot_addr(*dest, *slot),
            MirInstr::GlobalAddr { dest, global } => self.emit_global_addr(*dest, *global),
            MirInstr::Offset { dest, base, bytes } => self.emit_offset(*dest, *base, *bytes),
            MirInstr::Index {
                dest,
                base,
                index,
                scale,
            } => self.emit_index(*dest, *base, *index, *scale),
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
            MirInstr::VectorBinary { .. } => self.emit_vector_binary(instr),
            MirInstr::VectorUnary { .. } => self.emit_vector_unary(instr),
            MirInstr::VectorCompare { .. } => self.emit_vector_compare(instr),
            MirInstr::ScanEq { .. } => self.emit_scan_eq(instr),
            MirInstr::ShuffleLut { .. } => self.emit_shuffle_lut(instr),
            MirInstr::Zero { address, bytes } => self.emit_zero(*address, *bytes),
            MirInstr::Opaque { name, .. } => Err(BackendError::new(format!(
                "native backend does not support opaque operation `{name}`"
            ))),
            MirInstr::BoundsCheck { index, length } => self.emit_bounds_check(*index, *length),
            MirInstr::Select {
                dest,
                condition,
                then_value,
                else_value,
            } => self.emit_select(*dest, *condition, *then_value, *else_value),
            MirInstr::ReadEvent { dest, events } => self.emit_read_event(*dest, events),
            MirInstr::Prefetch { address, locality } => self.emit_prefetch(*address, *locality),
        }
    }

    fn emit_read_event(&mut self, dest: MirVReg, events: &[String]) -> Result<(), BackendError> {
        let (table, count) = self.layout.event_table(self.asm, events);
        self.asm.lea_rip(Reg::R10, table);
        self.asm.mov_imm64(Reg::R11, count);
        let read_event = self.layout.read_event();
        self.asm.call_label(read_event);
        self.store(dest)
    }
}
