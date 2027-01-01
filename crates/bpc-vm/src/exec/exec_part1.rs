use super::{Vm, MirProgram, Memory, FunctionId, VmError, MAX_CALL_DEPTH, frame, MirTerminator, reg, MirFunction, MirInstr, Frame, set, eval_binary, reg_type, UnaryOp, float_negate, unary, cast, bounds_check, select_instr};
impl<'a> Vm<'a> {
    pub(crate) fn new(
        program: &'a MirProgram,
        input: &'a [u8],
        services: crate::services::VmServices,
    ) -> Self {
        Self {
            program,
            memory: Memory::new(),
            output: Vec::new(),
            globals: Vec::new(),
            strings: Vec::new(),
            input,
            input_pos: 0,
            net: crate::net::NetState::new(),
            files: crate::file_io::FileState::new(),
            threads: crate::threads::ThreadState::new(),
            mmaps: crate::system::MmapTable::new(),
            services,
            probe: None,
            last_function: None,
            last_block: 0,
            last_instr: 0,
            steps: 0,
            depth: 0,
        }
    }

    pub(crate) fn setup_globals(&mut self) {
        for global in &self.program.globals {
            let bytes = usize::try_from(global.bytes).unwrap_or(0).max(1);
            let align = usize::try_from(global.align).unwrap_or(1).max(1);
            let address = self.memory.alloc_bytes_aligned(bytes, align);
            self.globals.push((global.id, address));
        }
    }

    pub fn call(
        &mut self,
        id: FunctionId,
        args: &[u64],
        sret: Option<u64>,
    ) -> Result<Option<u64>, VmError> {
        if self.depth >= MAX_CALL_DEPTH {
            return Err(VmError::new("call depth limit exceeded"));
        }
        self.depth += 1;
        let result = if self.probe_call(id) {
            self.call_inner(id, args, sret)
        } else {
            Err(VmError::new(crate::debug::DEBUG_ABORT_MESSAGE))
        };
        self.depth -= 1;
        if result.is_ok() {
            self.probe_return(id, &result);
        }
        result
    }

    fn probe_call(&mut self, id: FunctionId) -> bool {
        if self.probe.is_none() {
            return true;
        }
        let program = self.program;
        let depth = self.depth;
        let Some(function) = program.functions.iter().find(|function| function.id == id) else {
            return true;
        };
        self.probe
            .as_mut()
            .is_none_or(|probe| probe.on_call(function, depth) != crate::debug::StepAction::Abort)
    }

    fn probe_return(&mut self, id: FunctionId, result: &Result<Option<u64>, VmError>) {
        if self.probe.is_none() {
            return;
        }
        let depth = self.depth;
        let value = result.as_ref().ok().copied().flatten();
        if let Some(probe) = self.probe.as_mut() {
            let _ = probe.on_return(id, depth, value);
        }
    }

    pub(crate) fn debug_location(&self) -> Option<crate::error::DebugLocation> {
        let function = self.last_function?;
        Some(crate::error::DebugLocation {
            function,
            block: usize::try_from(self.last_block).unwrap_or(usize::MAX),
            instr: usize::try_from(self.last_instr).unwrap_or(usize::MAX),
        })
    }

    fn probe_step(
        &mut self,
        function: &MirFunction,
        block: usize,
        instr: usize,
        regs: &[u64],
    ) -> Result<(), VmError> {
        if self.probe.is_none() {
            return Ok(());
        }
        let program = self.program;
        let depth = self.depth;
        let step = crate::debug::DebugStep {
            program,
            function,
            block,
            instr,
            regs,
            depth,
        };
        let action = self
            .probe
            .as_mut()
            .map_or(crate::debug::StepAction::Continue, |probe| {
                probe.on_step(&step)
            });
        match action {
            crate::debug::StepAction::Continue => Ok(()),
            crate::debug::StepAction::Abort => {
                Err(VmError::new(crate::debug::DEBUG_ABORT_MESSAGE))
            }
        }
    }

    fn call_inner(
        &mut self,
        id: FunctionId,
        args: &[u64],
        sret: Option<u64>,
    ) -> Result<Option<u64>, VmError> {
        let function = self
            .program
            .functions
            .iter()
            .find(|function| function.id == id)
            .cloned()
            .ok_or_else(|| VmError::new(format!("missing function {}", id.index())))?;
        let frame = frame::allocate(&mut self.memory, &function)?;
        let mut regs = vec![0_u64; function.vregs.len()];
        for (param, value) in function.params.iter().zip(args.iter()) {
            if let Some(slot) = regs.get_mut(param.index()) {
                *slot = *value;
            }
        }
        if let (Some(sret_reg), Some(address)) = (function.sret, sret)
            && let Some(slot) = regs.get_mut(sret_reg.index())
        {
            *slot = address;
        }
        let mut block = function.entry;
        self.last_function = Some(function.id);
        loop {
            let Some(current) = function.blocks.get(block.index()) else {
                return Err(VmError::new(format!(
                    "function `{}` jumped to missing block {}",
                    function.name,
                    block.index()
                )));
            };
            let block_number = u32::try_from(block.index()).unwrap_or(u32::MAX);
            for (index, instr) in current.instrs.iter().enumerate() {
                self.steps = self.steps.saturating_add(1);
                self.last_block = block_number;
                self.last_instr = u32::try_from(index).unwrap_or(u32::MAX);
                if self.steps > 50_000_000 {
                    return Err(VmError::new("execution step limit exceeded"));
                }
                if self.probe.is_some() {
                    self.probe_step(&function, block.index(), index, &regs)?;
                }
                self.execute(&function, instr, &mut regs, &frame)?;
            }
            let Some(terminator) = &current.terminator else {
                return Err(VmError::new(format!(
                    "function `{}` block {} has no terminator",
                    function.name,
                    block.index()
                )));
            };
            match terminator {
                MirTerminator::Goto(target) => block = *target,
                MirTerminator::Branch {
                    condition,
                    then_block,
                    else_block,
                } => {
                    let value = reg(&regs, *condition)?;
                    block = if value == 0 { *else_block } else { *then_block };
                }
                MirTerminator::Return(value) => {
                    let result = value.map(|item| reg(&regs, item)).transpose()?;
                    return Ok(result);
                }
                MirTerminator::Unreachable => {
                    return Err(VmError::new("reached unreachable MIR terminator"));
                }
            }
        }
    }

    fn execute(
        &mut self,
        function: &MirFunction,
        instr: &MirInstr,
        regs: &mut [u64],
        frame: &Frame,
    ) -> Result<(), VmError> {
        match instr {
            MirInstr::Const { dest, value } => {
                let value = self.constant(value)?;
                set(regs, *dest, value)
            }
            MirInstr::Copy { dest, source } => {
                let value = reg(regs, *source)?;
                set(regs, *dest, value)
            }
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => {
                let value = eval_binary(function, *op, *left, *right, regs)?;
                set(regs, *dest, value)
            }
            MirInstr::MulHigh { dest, left, right } => {
                let lhs = u128::from(reg(regs, *left)?);
                let rhs = u128::from(reg(regs, *right)?);
                set(regs, *dest, ((lhs * rhs) >> 64) as u64)
            }
            MirInstr::Unary { dest, op, operand } => {
                let value = reg(regs, *operand)?;
                let ty = reg_type(function, *operand);
                let value = if ty.is_float() && matches!(op, UnaryOp::Negate) {
                    float_negate(value)
                } else {
                    unary(*op, value)
                };
                set(regs, *dest, value)
            }
            MirInstr::Cast {
                dest,
                operand,
                target,
            } => {
                let value = reg(regs, *operand)?;
                let source = reg_type(function, *operand);
                let value = cast(value, &source, target);
                set(regs, *dest, value)
            }
            MirInstr::FuncAddr { dest, function } => {
                set(regs, *dest, u64::try_from(function.index()).unwrap_or(0))
            }
            MirInstr::Call {
                dest,
                callee,
                args,
                sret,
            } => self.call_instr(regs, *dest, *callee, args, *sret),
            MirInstr::SlotAddr { dest, slot } => {
                let offset = frame.offsets.get(slot.index()).copied().unwrap_or(0);
                set(regs, *dest, frame.base.saturating_add(offset))
            }
            MirInstr::GlobalAddr { dest, global } => set(regs, *dest, self.global(*global)?),
            MirInstr::Offset { dest, base, bytes } => {
                let value = reg(regs, *base)?.wrapping_add_signed(*bytes);
                set(regs, *dest, value)
            }
            MirInstr::Index {
                dest,
                base,
                index,
                scale,
            } => {
                let base = reg(regs, *base)?;
                let index = reg(regs, *index)?;
                let value = base.wrapping_add(index.wrapping_mul(u64::from(*scale)));
                set(regs, *dest, value)
            }
            MirInstr::Load { .. }
            | MirInstr::Store { .. }
            | MirInstr::LoadBe { .. }
            | MirInstr::StoreBe { .. }
            | MirInstr::MemCopy { .. }
            | MirInstr::Zero { .. } => self.exec_memory(instr, regs),
            MirInstr::ReadEvent { dest, events } => {
                let value = self.read_event(events)?;
                set(regs, *dest, value)
            }
            MirInstr::BoundsCheck { index, length } => bounds_check(regs, *index, *length),
            MirInstr::VectorBinary { .. }
            | MirInstr::VectorUnary { .. }
            | MirInstr::VectorCompare { .. }
            | MirInstr::VectorSimd { .. }
            | MirInstr::ScanEq { .. }
            | MirInstr::ShuffleLut { .. } => self.exec_simd(instr, regs),
            MirInstr::Select {
                dest,
                condition,
                then_value,
                else_value,
            } => select_instr(regs, *dest, *condition, *then_value, *else_value),
            MirInstr::Opaque { dest, .. } => set(regs, *dest, 0),
            MirInstr::Prefetch { .. } => Ok(()),
        }
    }
}
