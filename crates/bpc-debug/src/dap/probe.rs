use super::{DapServer, Flow, Frame, Snapshot, io};
use crate::json::Json;
use crate::stepping::StepMode;
use bpc_hir::FunctionId;
use bpc_mir::MirFunction;
use bpc_vm::{DebugProbe, DebugStep, StepAction};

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

impl DebugProbe for DapServer {
    fn on_call(&mut self, function: &MirFunction, depth: usize) -> StepAction {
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

    fn on_return(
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

    fn on_step(&mut self, step: &DebugStep<'_>) -> StepAction {
        let line = self.info.line_at(step.function.id, step.block, step.instr);
        let regs = step.regs.to_vec();
        self.snapshot = Some(Snapshot {
            function: step.function.id,
            name: step.function.name.clone(),
            line,
            depth: step.depth,
            block: step.block,
            instr: step.instr,
            regs: regs.clone(),
        });
        if let Some(frame) = self.frames.last_mut() {
            frame.line = line;
            frame.regs.clone_from(&regs);
        } else {
            let name = step.function.name.clone();
            self.frames.push(Frame {
                id: 0,
                name,
                function: step.function.id,
                line,
                regs,
            });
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
            self.report_stop(reason);
        }
        self.resume_action()
    }
}
