use super::{Session, Snapshot};
use bpc_vm::DebugStep;
use std::fmt::Write as _;
use std::io::Write;

const LIST_RADIUS: u32 = 5;
const DISAS_RADIUS: usize = 4;

impl Session {
    pub(super) fn add_breakpoints(&mut self, args: &[&str]) {
        if args.is_empty() {
            self.say("usage: break <line>");
            return;
        }
        let max_line = u32::try_from(self.info.lines.len()).unwrap_or(u32::MAX);
        for arg in args {
            let text = arg.rsplit(':').next().unwrap_or(arg);
            match text.parse::<u32>() {
                Ok(line) if line > 0 && line <= max_line => {
                    self.breakpoints.insert(line);
                    if self.info.has_line(line) {
                        self.say(&format!("breakpoint at line {line}"));
                    } else {
                        self.say(&format!(
                            "breakpoint at line {line} (no instruction maps here)"
                        ));
                    }
                }
                _ => self.say(&format!("invalid line `{arg}`")),
            }
        }
    }

    pub(super) fn remove_breakpoints(&mut self, args: &[&str]) {
        if args.is_empty() {
            self.breakpoints.clear();
            self.say("all breakpoints removed");
            return;
        }
        for arg in args {
            match arg.parse::<u32>() {
                Ok(line) if self.breakpoints.remove(&line) => {
                    self.say(&format!("breakpoint {line} removed"));
                }
                _ => self.say(&format!("no breakpoint at `{arg}`")),
            }
        }
    }

    pub(super) fn list_breakpoints(&mut self) {
        if self.breakpoints.is_empty() {
            self.say("no breakpoints");
            return;
        }
        let text = self
            .breakpoints
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        self.say(&format!("breakpoints: {text}"));
    }

    pub(super) fn list_source(&mut self, args: &[&str]) {
        let current = self
            .snapshot
            .as_ref()
            .map_or(1, |snapshot| snapshot.line.max(1));
        let center = args
            .first()
            .and_then(|arg| arg.parse::<u32>().ok())
            .unwrap_or(current);
        let max_line = u32::try_from(self.info.lines.len())
            .unwrap_or(u32::MAX)
            .max(1);
        let start = center.saturating_sub(LIST_RADIUS).max(1);
        let end = center.saturating_add(LIST_RADIUS).min(max_line);
        let current_line = self.snapshot.as_ref().map(|snapshot| snapshot.line);
        let mut text = String::new();
        for line in start..=end {
            let Some(source) = self.info.source_line(line) else {
                continue;
            };
            let mark = if self.breakpoints.contains(&line) {
                "B"
            } else {
                " "
            };
            let arrow = if Some(line) == current_line { ">" } else { " " };
            let _ = writeln!(text, "{arrow}{mark}{line:>4}: {source}");
        }
        let _ = write!(self.writer, "{text}");
    }

    pub(super) fn backtrace(&mut self) {
        if self.stack.is_empty() {
            self.say("no frames");
            return;
        }
        let lines = self
            .stack
            .iter()
            .enumerate()
            .map(|(index, frame)| {
                let location = if frame.line == 0 {
                    String::new()
                } else {
                    format!(" at line {}", frame.line)
                };
                format!("#{index} {} (depth {}){location}", frame.name, index + 1)
            })
            .collect::<Vec<_>>()
            .join("\n");
        self.say(&lines);
    }

    pub(super) fn show_locals(&mut self) {
        let Some(snapshot) = self.snapshot.clone() else {
            self.say("not stopped");
            return;
        };
        let params = self
            .info
            .function(snapshot.function)
            .map_or_else(Vec::new, |function| function.params.clone());
        if params.is_empty() {
            self.say("no symbolic parameters (use `regs`)");
            return;
        }
        let mut text = String::new();
        for param in &params {
            let value = snapshot.regs.get(param.vreg).copied().unwrap_or(0);
            let _ = writeln!(text, "{} {} = {value} (0x{value:x})", param.ty, param.name);
        }
        let _ = write!(self.writer, "{text}");
    }

    pub(super) fn show_regs(&mut self) {
        let Some(snapshot) = self.snapshot.clone() else {
            self.say("not stopped");
            return;
        };
        let mut text = String::new();
        for (index, value) in snapshot.regs.iter().enumerate() {
            let ty = self.info.type_name(snapshot.function, index);
            let _ = writeln!(text, "$v{index} {ty} = {value} (0x{value:x})");
        }
        let _ = write!(self.writer, "{text}");
    }

    pub(super) fn print_value(&mut self, args: &[&str]) {
        let Some(snapshot) = self.snapshot.clone() else {
            self.say("not stopped");
            return;
        };
        let Some(target) = args.first() else {
            self.say("usage: print <name|$vN|$pc|$line|$depth|$fn>");
            return;
        };
        let text = self
            .resolve_value(&snapshot, target)
            .unwrap_or_else(|| format!("unknown value `{target}`"));
        self.say(&text);
    }

    fn resolve_value(&self, snapshot: &Snapshot, target: &str) -> Option<String> {
        match target {
            "$line" => Some(snapshot.line.to_string()),
            "$depth" => Some(snapshot.depth.to_string()),
            "$fn" => Some(snapshot.name.clone()),
            "$pc" => Some(format!("{}.{}", snapshot.block, snapshot.instr)),
            other => self.resolve_symbol(snapshot, other),
        }
    }

    fn resolve_symbol(&self, snapshot: &Snapshot, target: &str) -> Option<String> {
        if let Some(index) = target.strip_prefix("$v") {
            let vreg = index.parse::<usize>().ok()?;
            let value = *snapshot.regs.get(vreg)?;
            return Some(format!("$v{vreg} = {value} (0x{value:x})"));
        }
        let function = self.info.function(snapshot.function)?;
        let param = function.params.iter().find(|param| param.name == target)?;
        let value = *snapshot.regs.get(param.vreg)?;
        Some(format!(
            "{} {} = {value} (0x{value:x})",
            param.ty, param.name
        ))
    }

    pub(super) fn disassemble(&mut self, args: &[&str], step: &DebugStep<'_>) {
        let Some(snapshot) = self.snapshot.clone() else {
            self.say("not stopped");
            return;
        };
        let radius = args
            .first()
            .and_then(|arg| arg.parse::<usize>().ok())
            .unwrap_or(DISAS_RADIUS);
        let Some(block) = step.function.blocks.get(snapshot.block) else {
            self.say("no block at current position");
            return;
        };
        let terminator = block
            .terminator
            .as_ref()
            .map_or_else(|| "none".to_owned(), |item| format!("{item:?}"));
        let mut text = format!(
            "function {} block {} terminator {terminator}\n",
            step.function.name, snapshot.block
        );
        let start = snapshot.instr.saturating_sub(radius);
        let last = block
            .instrs
            .len()
            .saturating_sub(1)
            .min(snapshot.instr.saturating_add(radius));
        for index in start..=last {
            if let Some(instr) = block.instrs.get(index) {
                let line = self.info.line_at(snapshot.function, snapshot.block, index);
                let mark = if index == snapshot.instr { "->" } else { "  " };
                let _ = writeln!(text, "{mark} {index:>4} [line {line}] {instr:?}");
            }
        }
        let _ = write!(self.writer, "{text}");
    }
}
