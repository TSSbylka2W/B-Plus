use crate::compile::DebugProgram;
use crate::info::{DebugInfo, Position};
use crate::json::Json;
use crate::stepping::StepMode;
use bpc_hir::FunctionId;
use bpc_vm::{DebugStep, VmError};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io::{BufRead, Write};
use std::rc::Rc;

mod handlers;
mod io;
mod probe;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Flow {
    Wait,
    Resume,
    Quit,
}

pub struct Frame {
    pub id: i64,
    pub name: String,
    pub function: FunctionId,
    pub line: u32,
    pub regs: Vec<u64>,
}

pub struct Snapshot {
    pub function: FunctionId,
    pub name: String,
    pub line: u32,
    pub depth: usize,
    pub block: usize,
    pub instr: usize,
    pub regs: Vec<u64>,
}

pub struct DapServer {
    pub info: DebugInfo,
    pub reader: Box<dyn BufRead>,
    pub writer: Box<dyn Write>,
    pub seq: i64,
    pub breakpoints: BTreeSet<u32>,
    pub mode: StepMode,
    pub last_stop_line: Option<u32>,
    pub frames: Vec<Frame>,
    pub snapshot: Option<Snapshot>,
    pub entry: String,
    pub started: bool,
    pub quit: bool,
}

struct SharedServer(Rc<RefCell<DapServer>>);

impl bpc_vm::DebugProbe for SharedServer {
    fn on_call(&mut self, function: &bpc_mir::MirFunction, depth: usize) -> bpc_vm::StepAction {
        self.0.borrow_mut().probe_call(function, depth)
    }

    fn on_return(
        &mut self,
        function: FunctionId,
        depth: usize,
        result: Option<u64>,
    ) -> bpc_vm::StepAction {
        self.0.borrow_mut().probe_return(function, depth, result)
    }

    fn on_step(&mut self, step: &DebugStep<'_>) -> bpc_vm::StepAction {
        self.0.borrow_mut().probe_step(step)
    }
}

pub fn serve(
    program: DebugProgram,
    reader: Box<dyn BufRead>,
    writer: Box<dyn Write>,
) -> Result<Vec<u8>, String> {
    let DebugProgram { mir, info } = program;
    let server = Rc::new(RefCell::new(DapServer::new(info, reader, writer)));
    {
        let mut guard = server.borrow_mut();
        guard.handshake()?;
        if guard.quit {
            return Ok(Vec::new());
        }
    }
    let probe = SharedServer(Rc::clone(&server));
    let outcome = bpc_vm::run_debug(&mir, &[], bpc_vm::VmServices::plain(), Box::new(probe));
    match outcome {
        Ok(output) => Ok(output.stdout),
        Err(error) if error.message() == bpc_vm::DEBUG_ABORT_MESSAGE => Ok(Vec::new()),
        Err(error) => {
            let message = {
                let mut guard = server.borrow_mut();
                guard.report_exception(&error)
            };
            Err(message)
        }
    }
}

impl DapServer {
    fn new(info: DebugInfo, reader: Box<dyn BufRead>, writer: Box<dyn Write>) -> Self {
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
            seq: 1,
            breakpoints: BTreeSet::new(),
            mode: StepMode::Stop,
            last_stop_line: None,
            frames: Vec::new(),
            snapshot: None,
            entry,
            started: false,
            quit: false,
        }
    }

    fn handshake(&mut self) -> Result<(), String> {
        loop {
            let Some(message) = io::read_message(&mut *self.reader)? else {
                self.quit = true;
                return Ok(());
            };
            match self.handle(&message)? {
                Flow::Wait => {}
                Flow::Resume => return Ok(()),
                Flow::Quit => {
                    self.quit = true;
                    return Ok(());
                }
            }
        }
    }

    fn next_seq(&mut self) -> i64 {
        let value = self.seq;
        self.seq += 1;
        value
    }

    pub fn respond(&mut self, request: &Json, body: Option<Json>) -> Result<(), String> {
        let request_seq = request.get("seq").and_then(Json::as_i64).unwrap_or(0);
        let command = request
            .get("command")
            .and_then(Json::as_str)
            .unwrap_or_default();
        let seq = self.next_seq();
        let mut items = vec![
            ("seq", Json::Int(seq)),
            ("type", Json::text("response")),
            ("request_seq", Json::Int(request_seq)),
            ("success", Json::Bool(true)),
            ("command", Json::text(command)),
        ];
        if let Some(body) = body {
            items.push(("body", body));
        }
        io::write_message(&mut *self.writer, &Json::object(items))
    }

    pub fn respond_error(&mut self, request: &Json, message: &str) -> Result<(), String> {
        let request_seq = request.get("seq").and_then(Json::as_i64).unwrap_or(0);
        let command = request
            .get("command")
            .and_then(Json::as_str)
            .unwrap_or_default();
        let seq = self.next_seq();
        let body = Json::object(vec![("error", Json::object(vec![
            ("id", Json::Int(1)),
            ("format", Json::text(message)),
        ]))]);
        let payload = Json::object(vec![
            ("seq", Json::Int(seq)),
            ("type", Json::text("response")),
            ("request_seq", Json::Int(request_seq)),
            ("success", Json::Bool(false)),
            ("command", Json::text(command)),
            ("message", Json::text(message)),
            ("body", body),
        ]);
        io::write_message(&mut *self.writer, &payload)
    }

    pub fn event(&mut self, name: &str, body: Option<Json>) -> Result<(), String> {
        let seq = self.next_seq();
        let mut items = vec![
            ("seq", Json::Int(seq)),
            ("type", Json::text("event")),
            ("event", Json::text(name)),
        ];
        if let Some(body) = body {
            items.push(("body", body));
        }
        io::write_message(&mut *self.writer, &Json::object(items))
    }

    pub fn should_stop(&self, step: &DebugStep<'_>, line: u32) -> bool {
        self.mode.should_stop(
            step.function.id,
            line,
            step.depth,
            &self.breakpoints,
            self.last_stop_line,
        )
    }

    fn exception_position(&self, error: &VmError) -> Position {
        let Some(location) = error.location() else {
            return Position::NONE;
        };
        let slot = self
            .info
            .function_index(location.function)
            .unwrap_or(usize::MAX);
        Position {
            slot,
            line: 0,
            column: 0,
            block: location.block,
            instr: location.instr,
        }
    }

    fn report_exception(&mut self, error: &VmError) -> String {
        let position = self.exception_position(error);
        let message = self.info.describe_error(position, error.message());
        let resolved = self.info.resolve(position);
        if resolved.line != 0
            && let Some(frame) = self.frames.last_mut()
        {
            frame.line = resolved.line;
        }
        let text = Json::text(&message);
        let body = Json::object(vec![
            ("reason", Json::text("exception")),
            ("threadId", Json::Int(1)),
            ("allThreadsStopped", Json::Bool(true)),
            ("description", text.clone()),
            ("text", text),
        ]);
        let _ = self.event("stopped", Some(body));
        let _ = self.event("terminated", None);
        message
    }
}
