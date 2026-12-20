use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{AluOp, Mem, Reg};
use bpc_mir::MirVReg;

impl Emitter<'_> {
    fn plain_param_source(&self, reg: MirVReg) -> Option<Reg> {
        if self.desc_of(reg).is_some() || self.known_const(reg).is_some() {
            return None;
        }
        match self.alloc_regs.get(reg.index()).copied().flatten() {
            Some(register @ (Reg::Rdx | Reg::R8 | Reg::R9)) => Some(register),
            _ => None,
        }
    }

    fn direct_call_label(&self, callee: MirVReg) -> Option<usize> {
        self.func_targets
            .get(callee.index())
            .copied()
            .flatten()
            .and_then(|function| self.layout.code_label(function))
    }

    pub(super) fn emit_call(
        &mut self,
        dest: Option<MirVReg>,
        callee: MirVReg,
        args: &[MirVReg],
        sret: Option<MirVReg>,
    ) -> Result<(), BackendError> {
        if sret.is_none()
            && let Some(kind) = self.builtin_target(callee)
            && self.emit_inline_builtin(dest, args, kind)?
        {
            return Ok(());
        }
        let total = args.len().saturating_add(usize::from(sret.is_some()));
        let mut values: Vec<MirVReg> = args.to_vec();
        if let Some(sret) = sret {
            values.push(sret);
        }
        let register_count = total.min(self.abi.param_regs.len());
        let targets: Vec<Reg> = self
            .abi
            .param_regs
            .iter()
            .copied()
            .take(register_count)
            .collect();
        let sources: Vec<Option<Reg>> = values[..register_count]
            .iter()
            .map(|value| self.plain_param_source(*value))
            .collect();
        let direct = self.direct_call_label(callee);
        let callee_stage = if direct.is_none() {
            self.plain_param_source(callee)
        } else {
            None
        };
        if let Some(source) = callee_stage {
            self.asm.mov_reg(Reg::R10, source);
        }
        let stack_area = self.emit_stack_arguments(&values[register_count..])?;
        self.emit_call_arguments(&values[..register_count], &targets, &sources)?;
        self.emit_call_target(callee, direct, callee_stage.is_some())?;
        if let Some(area) = stack_area {
            self.asm.alu_imm32(AluOp::Add, Reg::Rsp, area);
        }
        if let Some(dest) = dest {
            self.store(dest)?;
        }
        Ok(())
    }

    fn emit_stack_arguments(&mut self, values: &[MirVReg]) -> Result<Option<i32>, BackendError> {
        if values.is_empty() {
            return Ok(None);
        }
        let slots = values
            .len()
            .checked_mul(8)
            .ok_or_else(|| BackendError::new("call stack arguments are too large"))?;
        let shadow = if self.abi.shadow { 32 } else { 0 };
        let total = slots
            .checked_add(shadow)
            .ok_or_else(|| BackendError::new("call stack arguments are too large"))?;
        let area = crate::regalloc::align_frame(total)
            .and_then(|bytes| i32::try_from(bytes).ok())
            .ok_or_else(|| BackendError::new("call stack arguments are too large"))?;
        self.asm.alu_imm32(AluOp::Subtract, Reg::Rsp, area);
        for (index, value) in values.iter().enumerate() {
            self.load_into(*value, Reg::Rax)?;
            let disp = i32::try_from(shadow + index * 8)
                .map_err(|_| BackendError::new("call stack arguments are too large"))?;
            self.asm.mov_mem_reg(Mem::new(Reg::Rsp, disp), Reg::Rax);
        }
        Ok(Some(area))
    }

    fn emit_call_target(
        &mut self,
        callee: MirVReg,
        direct: Option<usize>,
        staged: bool,
    ) -> Result<(), BackendError> {
        if let Some(label) = direct {
            self.asm.call_label(label);
            return Ok(());
        }
        if staged {
            self.asm.mov_reg(Reg::R11, Reg::R10);
        } else {
            self.load_into(callee, Reg::R11)?;
        }
        self.asm.call_reg(Reg::R11);
        Ok(())
    }

    fn emit_call_arguments(
        &mut self,
        values: &[MirVReg],
        targets: &[Reg],
        sources: &[Option<Reg>],
    ) -> Result<(), BackendError> {
        let placed = self.place_register_arguments(targets, sources);
        for index in 0..values.len() {
            if placed.get(index).copied().unwrap_or(false) {
                continue;
            }
            let Some(value) = values.get(index).copied() else {
                continue;
            };
            let Some(target) = targets.get(index).copied() else {
                continue;
            };
            self.load_into(value, target)?;
        }
        Ok(())
    }

    fn place_register_arguments(&mut self, targets: &[Reg], sources: &[Option<Reg>]) -> Vec<bool> {
        let mut placed = vec![false; targets.len()];
        let mut pending: Vec<(Reg, Reg, usize)> = Vec::new();
        for (index, target) in targets.iter().copied().enumerate() {
            if let Some(source) = sources.get(index).copied().flatten() {
                pending.push((target, source, index));
            }
        }
        self.resolve_register_moves(&mut pending, &mut placed);
        placed
    }

    fn resolve_register_moves(
        &mut self,
        pending: &mut Vec<(Reg, Reg, usize)>,
        placed: &mut [bool],
    ) {
        while !pending.is_empty() {
            let mut ready: Option<usize> = None;
            for (index, (target, _, _)) in pending.iter().enumerate() {
                let mut used = false;
                for (other, (_, source, _)) in pending.iter().enumerate() {
                    if other != index && source == target {
                        used = true;
                        break;
                    }
                }
                if !used {
                    ready = Some(index);
                    break;
                }
            }
            if let Some(index) = ready {
                let (target, source, position) = pending.remove(index);
                if target != source {
                    self.asm.mov_reg(target, source);
                }
                mark_placed(placed, Some(position));
                continue;
            }
            let (target, source, position) = pending.remove(0);
            self.asm.mov_reg(Reg::R11, target);
            self.asm.mov_reg(target, source);
            mark_placed(placed, Some(position));
            for entry in pending.iter_mut() {
                if entry.1 == target {
                    entry.1 = Reg::R11;
                }
            }
        }
    }
}

fn mark_placed(placed: &mut [bool], index: Option<usize>) {
    if let Some(index) = index
        && let Some(slot) = placed.get_mut(index)
    {
        *slot = true;
    }
}
