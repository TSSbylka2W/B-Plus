use super::{DapServer, Flow, Frame, Snapshot, io};
use crate::json::Json;
use crate::stepping::StepMode;
use bpc_hir::FunctionId;
use bpc_mir::MirFunction;
use bpc_vm::{DebugStep, StepAction};

impl DapServer {
    fn resume_action(&self) -> StepAction {
        if self.quit {
            StepAction::Abort
        } else {
            StepAction::Continue
        }
    }

    fn wait_for_resume(&mut self) {
        loop {
            let Ok(Some(message)) = io::read_message(&mut *self.reader) else {
                self.quit = true;
                return;
            };
            match self.handle(&message) {
                Ok(Flow::Wait) => {}
                Ok(Flow::Resume) => return,
                Ok(Flow::Quit) | Err(_) => {
                    self.quit = true;
                    return;
                }
            }
        }
    }

    fn report_stop(&mut self, reason: &str) {
        let body = Json::object(vec![
            ("reason", Json::text(reason)),
            ("threadId", Json::Int(1)),
            ("allThreadsStopped", Json::Bool(true)),
        ]);
        if self.event("stopped", Some(body)).is_err() {
            self.quit = true;
            return;
        }
        self.wait_for_resume();
    }

    fn finish_session(&mut self) {
        let _ = self.event("terminated", None);
        while let Ok(Some(message)) = io::read_message(&mut *self.reader) {
            match self.handle(&message) {
                Ok(Flow::Wait | Flow::Resume) => {}
                Ok(Flow::Quit) | Err(_) => break,
            }
        }
        self.quit = true;
    }
}

impl bpc_vm::DebugProbe for DapServer {
    fn on_call(&mut self, function: &MirFunction, depth: usize) -> StepAction {
        self.probe_call(function, depth)
    }

    fn on_return(
        &mut self,
        function: FunctionId,
        depth: usize,
        result: Option<u64>,
    ) -> StepAction {
        self.probe_return(function, depth, result)
    }

    fn on_step(&mut self, step: &DebugStep<'_>) -> StepAction {
        self.probe_step(step)
    }
}

impl DapServer {
    pub(super) fn probe_call(&mut self, function: &MirFunction, depth: usize) -> StepAction {
        self.frames.truncate(depth.saturating_sub(1));
        let id = i64::try_from(self.frames.len()).unwrap_or(0);
        let name = function.name.clone();
        self.frames.push(Frame {
            id,
            name,
            function: function.id,
            line: 0,
            regs: Vec::new(),
        });
        self.resume_action()
    }

    pub(super) fn probe_return(
        &mut self,
        _function: FunctionId,
        depth: usize,
        _result: Option<u64>,
    ) -> StepAction {
        self.frames.truncate(depth);
        if depth == 0 && !self.quit {
            self.finish_session();
        }
        StepAction::Continue
    }

    fn capture(&mut self, step: &DebugStep<'_>, line: u32) {
        self.snapshot = Some(Snapshot {
            function: step.function.id,
            name: step.function.name.clone(),
            line,
            depth: step.depth,
            block: step.block,
            instr: step.instr,
            regs: step.regs.to_vec(),
        });
        if let Some(frame) = self.frames.last_mut() {
            frame.regs = step.regs.to_vec();
        } else {
            self.frames.push(Frame {
                id: 0,
                name: step.function.name.clone(),
                function: step.function.id,
                line,
                regs: step.regs.to_vec(),
            });
        }
    }

    pub(super) fn probe_step(&mut self, step: &DebugStep<'_>) -> StepAction {
        let line = self.info.line_at(step.function.id, step.block, step.instr);
        if let Some(frame) = self.frames.last_mut() {
            frame.line = line;
        }
        if self.started
            && matches!(self.mode, StepMode::Continue)
            && self.breakpoints.is_empty()
        {
            return self.resume_action();
        }
        if !self.started {
            if !self.entry.is_empty() && step.function.name != self.entry {
                return StepAction::Continue;
            }
            self.started = true;
        }
        if self.should_stop(step, line) {
            let reason = match self.mode {
                StepMode::Stop => "entry",
                StepMode::Continue => "breakpoint",
                _ => "step",
            };
            self.last_stop_line = Some(line);
            self.mode = StepMode::Continue;
            self.capture(step, line);
            self.report_stop(reason);
        }
        self.resume_action()
    }
}
