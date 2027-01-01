use super::{Flow, Session};
use crate::stepping::StepMode;
use bpc_vm::DebugStep;

const HELP_TEXT: &str = "commands:
  help | h                 show this help
  continue | c             resume execution until the next breakpoint
  step | s                 step into the next source line
  next | n                 step over calls
  finish | f               run until the current function returns
  break | b <line>         set a breakpoint at a source line
  delete | d <line>        remove a breakpoint (delete with no arguments clears all)
  breakpoints | bl         list breakpoints
  list | l [line]          list source around a line
  backtrace | bt           show the call stack
  locals                   show parameters of the current function
  regs                     show all virtual registers
  print | p <name>         print a parameter, $vN, $pc, $line, $depth or $fn
  disas | dis [radius]     disassemble the current MIR block
  quit | q                 end the debug session";

impl Session {
    pub(super) fn execute(&mut self, command: &str, step: &DebugStep<'_>) -> Flow {
        let mut parts = command.split_whitespace();
        let Some(name) = parts.next() else {
            return Flow::Wait;
        };
        let args = parts.collect::<Vec<&str>>();
        match name {
            "h" | "help" => {
                self.say(HELP_TEXT);
                Flow::Wait
            }
            "c" | "continue" | "cont" => {
                self.mode = StepMode::Continue;
                Flow::Resume
            }
            "s" | "step" => {
                self.arm_step_in();
                Flow::Resume
            }
            "n" | "next" => {
                self.arm_step_over();
                Flow::Resume
            }
            "f" | "finish" => {
                self.arm_step_out();
                Flow::Resume
            }
            "b" | "break" => {
                self.add_breakpoints(&args);
                Flow::Wait
            }
            "d" | "delete" => {
                self.remove_breakpoints(&args);
                Flow::Wait
            }
            "bl" | "breakpoints" => {
                self.list_breakpoints();
                Flow::Wait
            }
            "l" | "list" => {
                self.list_source(&args);
                Flow::Wait
            }
            "bt" | "backtrace" | "where" => {
                self.backtrace();
                Flow::Wait
            }
            "locals" => {
                self.show_locals();
                Flow::Wait
            }
            "regs" => {
                self.show_regs();
                Flow::Wait
            }
            "p" | "print" => {
                self.print_value(&args);
                Flow::Wait
            }
            "dis" | "disas" => {
                self.disassemble(&args, step);
                Flow::Wait
            }
            "q" | "quit" | "exit" => Flow::Quit,
            other => {
                self.say(&format!("unknown command `{other}` — try `help`"));
                Flow::Wait
            }
        }
    }

    fn arm_step_in(&mut self) {
        match &self.snapshot {
            Some(snapshot) if snapshot.line != 0 => {
                self.mode = StepMode::StepIn {
                    function: snapshot.function,
                    line: snapshot.line,
                };
            }
            _ => self.mode = StepMode::Stop,
        }
    }

    fn arm_step_over(&mut self) {
        match &self.snapshot {
            Some(snapshot) if snapshot.line != 0 => {
                self.mode = StepMode::StepOver {
                    function: snapshot.function,
                    line: snapshot.line,
                    depth: snapshot.depth,
                };
            }
            _ => self.mode = StepMode::Stop,
        }
    }

    fn arm_step_out(&mut self) {
        match &self.snapshot {
            Some(snapshot) if snapshot.depth > 1 => {
                self.mode = StepMode::StepOut {
                    depth: snapshot.depth,
                };
            }
            _ => self.mode = StepMode::Continue,
        }
    }
}
