use bpc_hir::FunctionId;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepMode {
    Stop,
    Continue,
    StepIn {
        function: FunctionId,
        line: u32,
    },
    StepOver {
        function: FunctionId,
        line: u32,
        depth: usize,
    },
    StepOut {
        depth: usize,
    },
}

impl StepMode {
    pub fn should_stop(
        self,
        function: FunctionId,
        line: u32,
        depth: usize,
        breakpoints: &BTreeSet<u32>,
        last_stop_line: Option<u32>,
    ) -> bool {
        match self {
            Self::Stop => true,
            Self::Continue => {
                line != 0 && breakpoints.contains(&line) && last_stop_line != Some(line)
            }
            Self::StepIn {
                function: start_function,
                line: start_line,
            } => function != start_function || line != start_line,
            Self::StepOver {
                function: start_function,
                line: start_line,
                depth: start_depth,
            } => {
                if depth < start_depth {
                    return true;
                }
                depth == start_depth && (function != start_function || line != start_line)
            }
            Self::StepOut { depth: start_depth } => depth < start_depth,
        }
    }
}
