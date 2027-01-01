use crate::info::{DebugInfo, Position};
use crate::stepping::StepMode;
use bpc_hir::FunctionId;
use bpc_mir::MirFunction;
use bpc_vm::{DebugProbe, DebugStep, StepAction};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::{BufRead, Write};
use std::rc::Rc;

#[derive(Clone, Debug)]
struct FrameInfo {
    name: String,
    line: u32,
}

#[derive(Clone, Debug)]
struct Snapshot {
    function: FunctionId,
    name: String,
    block: usize,
    instr: usize,
    line: u32,
    depth: usize,
    regs: Vec<u64>,
}

enum Flow {
    Wait,
    Resume,
    Quit,
}

pub enum RunOutcome {
    Finished { stdout: Vec<u8> },
    Aborted,
}

struct SharedSession(Rc<RefCell<Session>>);

impl DebugProbe for SharedSession {
    fn on_call(&mut self, function: &MirFunction, depth: usize) -> StepAction {
        self.0.borrow_mut().probe_call(function, depth)
    }

    fn on_return(&mut self, function: FunctionId, depth: usize, result: Option<u64>) -> StepAction {
        self.0.borrow_mut().probe_return(function, depth, result)
    }

    fn on_step(&mut self, step: &DebugStep<'_>) -> StepAction {
        self.0.borrow_mut().probe_step(step)
    }
}

pub fn run_session(
    program: crate::compile::DebugProgram,
    reader: Box<dyn BufRead>,
    writer: Box<dyn Write>,
) -> Result<RunOutcome, String> {
    let crate::compile::DebugProgram { mir, info } = program;
    let session = Rc::new(RefCell::new(Session::new(info, reader, writer)));
    let probe = SharedSession(Rc::clone(&session));
    let outcome = bpc_vm::run_debug(&mir, &[], bpc_vm::VmServices::plain(), Box::new(probe));
    match outcome {
        Ok(output) => Ok(RunOutcome::Finished {
            stdout: output.stdout,
        }),
        Err(error) if error.message() == bpc_vm::DEBUG_ABORT_MESSAGE => Ok(RunOutcome::Aborted),
        Err(error) => {
            let text = session.borrow().describe_error(&error);
            Err(text)
        }
    }
}

pub struct Session {
    info: DebugInfo,
    reader: Box<dyn BufRead>,
    writer: Box<dyn Write>,
    breakpoints: BTreeSet<u32>,
    mode: StepMode,
    last_stop_line: Option<u32>,
    stack: Vec<FrameInfo>,
    snapshot: Option<Snapshot>,
    entry: Option<FunctionId>,
    slot_cache: Option<usize>,
    position: Position,
    started: bool,
    quit: bool,
}

impl Session {
    pub fn new(info: DebugInfo, reader: Box<dyn BufRead>, writer: Box<dyn Write>) -> Self {
        let entry = info
            .functions
            .iter()
            .find(|function| function.name == "main")
            .map(|function| function.id);
        Self {
            info,
            reader,
            writer,
            breakpoints: BTreeSet::new(),
            mode: StepMode::Stop,
            last_stop_line: None,
            stack: Vec::new(),
            snapshot: None,
            entry,
            slot_cache: None,
            position: Position::NONE,
            started: false,
            quit: false,
        }
    }

    fn say(&mut self, text: &str) {
        let _ = writeln!(self.writer, "{text}");
    }

    fn read_command(&mut self) -> Option<String> {
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(line.trim().to_owned()),
        }
    }

    fn slot_for(&mut self, id: FunctionId) -> usize {
        if let Some(slot) = self.slot_cache
            && self
                .info
                .functions
                .get(slot)
                .is_some_and(|function| function.id == id)
        {
            return slot;
        }
        let slot = self.info.function_index(id).unwrap_or(0);
        self.slot_cache = Some(slot);
        slot
    }

    fn resume_action(&self) -> StepAction {
        if self.quit {
            StepAction::Abort
        } else {
            StepAction::Continue
        }
    }

    fn should_stop(&self, step: &DebugStep<'_>, line: u32) -> bool {
        self.mode.should_stop(
            step.function.id,
            line,
            step.depth,
            &self.breakpoints,
            self.last_stop_line,
        )
    }

    fn report_stop(&mut self, step: &DebugStep<'_>, line: u32) {
        let location = if line == 0 {
            format!(
                "{} block {} instr {}",
                step.function.name, step.block, step.instr
            )
        } else {
            format!("{}:{}", self.info.file, line)
        };
        let mut text = format!(
            "stopped at {location} in {} (depth {})",
            step.function.name, step.depth
        );
        if let Some(source) = self.info.source_line(line) {
            let _ = write!(text, "\n{line:>4}: {source}");
        }
        self.say(&text);
    }

    fn command_loop(&mut self, step: &DebugStep<'_>) {
        loop {
            match self.read_command() {
                None => {
                    self.quit = true;
                    return;
                }
                Some(command) => match self.execute(&command, step) {
                    Flow::Wait => {}
                    Flow::Resume => return,
                    Flow::Quit => {
                        self.quit = true;
                        return;
                    }
                },
            }
        }
    }

    pub fn describe_error(&self, error: &bpc_vm::VmError) -> String {
        let position = error.location().map_or(self.position, |location| Position {
            slot: self
                .info
                .function_index(location.function)
                .unwrap_or(usize::MAX),
            line: 0,
            column: 0,
            block: location.block,
            instr: location.instr,
        });
        self.info.describe_error(position, error.message())
    }

    fn probe_call(&mut self, function: &MirFunction, depth: usize) -> StepAction {
        self.stack.truncate(depth.saturating_sub(1));
        self.stack.push(FrameInfo {
            name: function.name.clone(),
            line: 0,
        });
        self.slot_cache = self.info.function_index(function.id);
        self.resume_action()
    }

    fn probe_return(
        &mut self,
        _function: FunctionId,
        depth: usize,
        _result: Option<u64>,
    ) -> StepAction {
        self.stack.truncate(depth);
        StepAction::Continue
    }

    fn probe_step(&mut self, step: &DebugStep<'_>) -> StepAction {
        let slot = self.slot_for(step.function.id);
        self.position = Position {
            slot,
            line: 0,
            column: 0,
            block: step.block,
            instr: step.instr,
        };
        if self.started
            && matches!(self.mode, StepMode::Continue)
            && self.breakpoints.is_empty()
        {
            return self.resume_action();
        }
        let line = self.info.line_at_slot(slot, step.block, step.instr);
        if let Some(frame) = self.stack.last_mut() {
            frame.line = line;
        } else {
            self.stack.push(FrameInfo {
                name: step.function.name.clone(),
                line,
            });
        }
        if !self.started {
            if let Some(entry) = self.entry
                && step.function.id != entry
            {
                return StepAction::Continue;
            }
            self.started = true;
        }
        if self.should_stop(step, line) {
            self.last_stop_line = Some(line);
            self.mode = StepMode::Continue;
            self.snapshot = Some(Snapshot {
                function: step.function.id,
                name: step.function.name.clone(),
                block: step.block,
                instr: step.instr,
                line,
                depth: step.depth,
                regs: step.regs.to_vec(),
            });
            self.report_stop(step, line);
            self.command_loop(step);
        }
        self.resume_action()
    }
}

mod commands;
mod flow;
