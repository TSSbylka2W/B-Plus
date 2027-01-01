use crate::info::DebugInfo;
use crate::stepping::StepMode;
use bpc_hir::FunctionId;
use bpc_mir::MirFunction;
use bpc_vm::{DebugProbe, DebugStep, StepAction};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::{BufRead, Write};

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

pub fn run_session(
    program: crate::compile::DebugProgram,
    reader: Box<dyn BufRead>,
    writer: Box<dyn Write>,
) -> Result<RunOutcome, String> {
    let crate::compile::DebugProgram { mir, info } = program;
    let session = Session::new(info, reader, writer);
    let outcome = bpc_vm::run_debug(&mir, &[], bpc_vm::VmServices::plain(), Box::new(session));
    match outcome {
        Ok(output) => Ok(RunOutcome::Finished {
            stdout: output.stdout,
        }),
        Err(error) if error.message() == bpc_vm::DEBUG_ABORT_MESSAGE => Ok(RunOutcome::Aborted),
        Err(error) => Err(error.message().to_owned()),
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
    entry: String,
    started: bool,
    quit: bool,
}

impl Session {
    pub fn new(info: DebugInfo, reader: Box<dyn BufRead>, writer: Box<dyn Write>) -> Self {
        let has_main = info
            .functions
            .iter()
            .any(|function| function.name == "main");
        let entry = if has_main {
            "main".to_owned()
        } else {
            String::new()
        };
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

}

impl DebugProbe for Session {
    fn on_call(&mut self, function: &MirFunction, depth: usize) -> StepAction {
        self.stack.truncate(depth.saturating_sub(1));
        self.stack.push(FrameInfo {
            name: function.name.clone(),
            line: 0,
        });
        if self.quit {
            StepAction::Abort
        } else {
            StepAction::Continue
        }
    }

    fn on_return(&mut self, _function: FunctionId, depth: usize, _result: Option<u64>) -> StepAction {
        self.stack.truncate(depth);
        StepAction::Continue
    }

    fn on_step(&mut self, step: &DebugStep<'_>) -> StepAction {
        let line = self.info.line_at(step.function.id, step.block, step.instr);
        self.snapshot = Some(Snapshot {
            function: step.function.id,
            name: step.function.name.clone(),
            block: step.block,
            instr: step.instr,
            line,
            depth: step.depth,
            regs: step.regs.to_vec(),
        });
        if let Some(frame) = self.stack.last_mut() {
            frame.line = line;
        } else {
            self.stack.push(FrameInfo {
                name: step.function.name.clone(),
                line,
            });
        }
        if !self.started {
            if !self.entry.is_empty() && step.function.name != self.entry {
                return StepAction::Continue;
            }
            self.started = true;
        }
        if self.should_stop(step, line) {
            self.last_stop_line = Some(line);
            self.mode = StepMode::Continue;
            self.report_stop(step, line);
            self.command_loop(step);
        }
        if self.quit {
            StepAction::Abort
        } else {
            StepAction::Continue
        }
    }
}

mod commands;
mod flow;
