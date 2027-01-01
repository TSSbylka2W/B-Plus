use super::{DapServer, Flow, Frame, Snapshot};
use crate::json::Json;
use crate::stepping::StepMode;

const REGISTERS_BASE: i64 = 1_000;

#[derive(Clone, Copy)]
enum StepRequest {
    Into,
    Over,
    Out,
}

impl DapServer {
    pub(super) fn handle(&mut self, message: &Json) -> Result<Flow, String> {
        if message.get("type").and_then(Json::as_str) != Some("request") {
            return Ok(Flow::Wait);
        }
        let command = message
            .get("command")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned();
        match command.as_str() {
            "initialize" => self.on_initialize(message),
            "launch" | "attach" => self.respond(message, None).map(|()| Flow::Wait),
            "setBreakpoints" => self.on_set_breakpoints(message),
            "configurationDone" => self.respond(message, None).map(|()| Flow::Resume),
            "threads" => self.on_threads(message),
            "stackTrace" => self.on_stack_trace(message),
            "scopes" => self.on_scopes(message),
            "variables" => self.on_variables(message),
            "evaluate" => self.on_evaluate(message),
            "continue" | "pause" => self.on_continue(message),
            "next" => self.on_step(message, StepRequest::Over),
            "stepIn" => self.on_step(message, StepRequest::Into),
            "stepOut" => self.on_step(message, StepRequest::Out),
            "disconnect" | "terminate" => self.respond(message, None).map(|()| Flow::Quit),
            other => {
                let text = format!("unsupported command `{other}`");
                self.respond_error(message, &text).map(|()| Flow::Wait)
            }
        }
    }

    fn on_initialize(&mut self, message: &Json) -> Result<Flow, String> {
        let body = Json::object(vec![
            ("supportsConfigurationDoneRequest", Json::Bool(true)),
            ("supportsTerminateRequest", Json::Bool(true)),
            ("supportsEvaluateForHovers", Json::Bool(true)),
        ]);
        self.respond(message, Some(body))?;
        self.event("initialized", None)?;
        Ok(Flow::Wait)
    }

    fn on_set_breakpoints(&mut self, message: &Json) -> Result<Flow, String> {
        self.breakpoints.clear();
        let mut verified = Vec::new();
        let requested = message
            .get("arguments")
            .and_then(|args| args.get("breakpoints"))
            .and_then(Json::as_array)
            .map_or_else(Vec::new, <[Json]>::to_vec);
        for item in &requested {
            let Some(line) = item
                .get("line")
                .and_then(Json::as_i64)
                .and_then(|value| u32::try_from(value).ok())
            else {
                continue;
            };
            self.breakpoints.insert(line);
            let ok = self.info.has_line(line);
            verified.push(Json::object(vec![
                ("verified", Json::Bool(ok)),
                ("line", Json::Int(i64::from(line))),
            ]));
        }
        let body = Json::object(vec![("breakpoints", Json::Array(verified))]);
        self.respond(message, Some(body)).map(|()| Flow::Wait)
    }

    fn on_threads(&mut self, message: &Json) -> Result<Flow, String> {
        let thread = Json::object(vec![
            ("id", Json::Int(1)),
            ("name", Json::text("main")),
        ]);
        let body = Json::object(vec![("threads", Json::Array(vec![thread]))]);
        self.respond(message, Some(body)).map(|()| Flow::Wait)
    }

    fn on_stack_trace(&mut self, message: &Json) -> Result<Flow, String> {
        let name = short_name(&self.info.file);
        let frames = self
            .frames
            .iter()
            .rev()
            .map(|frame| {
                let source = Json::object(vec![
                    ("name", Json::text(&name)),
                    ("path", Json::text(&self.info.file)),
                ]);
                Json::object(vec![
                    ("id", Json::Int(frame.id)),
                    ("name", Json::text(&frame.name)),
                    ("line", Json::Int(i64::from(frame.line))),
                    ("column", Json::Int(1)),
                    ("source", source),
                ])
            })
            .collect::<Vec<_>>();
        let total = i64::try_from(frames.len()).unwrap_or(0);
        let body = Json::object(vec![
            ("stackFrames", Json::Array(frames)),
            ("totalFrames", Json::Int(total)),
        ]);
        self.respond(message, Some(body)).map(|()| Flow::Wait)
    }

    fn on_scopes(&mut self, message: &Json) -> Result<Flow, String> {
        let frame_id = message
            .get("arguments")
            .and_then(|args| args.get("frameId"))
            .and_then(Json::as_i64)
            .unwrap_or(0);
        let locals = Json::object(vec![
            ("name", Json::text("Locals")),
            ("variablesReference", Json::Int(frame_id + 1)),
            ("expensive", Json::Bool(false)),
        ]);
        let registers = Json::object(vec![
            ("name", Json::text("Registers")),
            ("variablesReference", Json::Int(REGISTERS_BASE + frame_id)),
            ("expensive", Json::Bool(false)),
        ]);
        let body = Json::object(vec![("scopes", Json::Array(vec![locals, registers]))]);
        self.respond(message, Some(body)).map(|()| Flow::Wait)
    }

    fn on_variables(&mut self, message: &Json) -> Result<Flow, String> {
        let reference = message
            .get("arguments")
            .and_then(|args| args.get("variablesReference"))
            .and_then(Json::as_i64)
            .unwrap_or(0);
        let mut variables = Vec::new();
        if reference >= REGISTERS_BASE {
            let index = reference - REGISTERS_BASE;
            if let Some(frame) = self.frame_at(index) {
                for (vreg, value) in frame.regs.iter().enumerate() {
                    let ty = self.info.type_name(frame.function, vreg);
                    variables.push(Json::object(vec![
                        ("name", Json::text(&format!("$v{vreg}"))),
                        ("value", Json::text(&format!("{value} (0x{value:x})"))),
                        ("type", Json::text(&ty)),
                        ("variablesReference", Json::Int(0)),
                    ]));
                }
            }
        } else if reference > 0
            && let Some(frame) = self.frame_at(reference - 1)
        {
            let params = self
                .info
                .function(frame.function)
                .map_or_else(Vec::new, |function| function.params.clone());
            for param in &params {
                let value = frame.regs.get(param.vreg).copied().unwrap_or(0);
                variables.push(Json::object(vec![
                    ("name", Json::text(&param.name)),
                    ("value", Json::text(&format!("{value} (0x{value:x})"))),
                    ("type", Json::text(&param.ty)),
                    ("variablesReference", Json::Int(0)),
                ]));
            }
        }
        let body = Json::object(vec![("variables", Json::Array(variables))]);
        self.respond(message, Some(body)).map(|()| Flow::Wait)
    }

    fn on_evaluate(&mut self, message: &Json) -> Result<Flow, String> {
        let expression = message
            .get("arguments")
            .and_then(|args| args.get("expression"))
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned();
        let Some(snapshot) = self.snapshot.as_ref() else {
            return self.respond_error(message, "not stopped").map(|()| Flow::Wait);
        };
        let Some(result) = self.evaluate_value(snapshot, &expression) else {
            let text = format!("unknown expression `{expression}`");
            return self.respond_error(message, &text).map(|()| Flow::Wait);
        };
        let body = Json::object(vec![
            ("result", Json::text(&result)),
            ("variablesReference", Json::Int(0)),
        ]);
        self.respond(message, Some(body)).map(|()| Flow::Wait)
    }

    fn on_continue(&mut self, message: &Json) -> Result<Flow, String> {
        self.respond(message, None)?;
        self.mode = StepMode::Continue;
        Ok(Flow::Resume)
    }

    fn on_step(&mut self, message: &Json, kind: StepRequest) -> Result<Flow, String> {
        self.respond(message, None)?;
        let Some(current) = self.snapshot.as_ref() else {
            return Ok(Flow::Wait);
        };
        let function = current.function;
        let line = current.line;
        let depth = current.depth;
        self.mode = match kind {
            StepRequest::Over => StepMode::StepOver {
                function,
                line,
                depth,
            },
            StepRequest::Out => {
                if depth <= 1 {
                    StepMode::Continue
                } else {
                    StepMode::StepOut { depth }
                }
            }
            StepRequest::Into => StepMode::StepIn { function, line },
        };
        Ok(Flow::Resume)
    }

    fn frame_at(&self, index: i64) -> Option<&Frame> {
        let position = usize::try_from(index).ok()?;
        self.frames.iter().find(|frame| {
            usize::try_from(frame.id).is_ok_and(|id| id == position)
        })
    }

    fn evaluate_value(&self, snapshot: &Snapshot, target: &str) -> Option<String> {
        match target {
            "$line" => return Some(snapshot.line.to_string()),
            "$depth" => return Some(snapshot.depth.to_string()),
            "$fn" => return Some(snapshot.name.clone()),
            "$pc" => return Some(format!("{}.{}", snapshot.block, snapshot.instr)),
            _ => {}
        }
        if let Some(index) = target.strip_prefix("$v") {
            let vreg = index.parse::<usize>().ok()?;
            let value = *snapshot.regs.get(vreg)?;
            return Some(format!("{value} (0x{value:x})"));
        }
        let function = self.info.function(snapshot.function)?;
        let param = function.params.iter().find(|param| param.name == target)?;
        let value = *snapshot.regs.get(param.vreg)?;
        Some(format!("{value} (0x{value:x})"))
    }
}

fn short_name(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_owned()
}
