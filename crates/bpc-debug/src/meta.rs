use std::fmt::Write as _;

pub const REPL_COMMANDS: &[(&str, &str)] = &[
    ("help | h", "show this help"),
    ("continue | c", "resume execution until the next breakpoint"),
    ("step | s", "step into the next source line"),
    ("next | n", "step over calls"),
    ("finish | f", "run until the current function returns"),
    ("break | b <line>", "set a breakpoint at a source line"),
    (
        "delete | d <line>",
        "remove a breakpoint (delete with no arguments clears all)",
    ),
    ("breakpoints | bl", "list breakpoints"),
    ("list | l [line]", "list source around a line"),
    ("backtrace | bt", "show the call stack"),
    ("locals", "show parameters of the current function"),
    ("regs", "show all virtual registers"),
    (
        "print | p <name>",
        "print a parameter, $vN, $pc, $line, $depth or $fn",
    ),
    ("disas | dis [radius]", "disassemble the current MIR block"),
    ("quit | q", "end the debug session"),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Layer {
    Hir,
    Bir,
    Mir,
    Cfg,
    Llvm,
}

impl Layer {
    pub const ALL: [Self; 5] = [Self::Hir, Self::Bir, Self::Mir, Self::Cfg, Self::Llvm];

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Hir => "hir",
            Self::Bir => "bir",
            Self::Mir => "mir",
            Self::Cfg => "cfg",
            Self::Llvm => "llvm",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Hir => "HIR",
            Self::Bir => "BIR",
            Self::Mir => "MIR",
            Self::Cfg => "CFG",
            Self::Llvm => "LLVM IR",
        }
    }
}

#[must_use]
pub fn repl_help() -> String {
    let mut out = String::from("commands:");
    for (name, description) in REPL_COMMANDS {
        let _ = write!(out, "\n  {name:<25}{description}");
    }
    out
}

#[must_use]
pub fn repl_commands_summary() -> String {
    REPL_COMMANDS
        .iter()
        .map(|(name, _)| name.replace(" | ", "|"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[must_use]
pub fn layers_summary() -> String {
    Layer::ALL
        .iter()
        .map(|layer| layer.label())
        .collect::<Vec<_>>()
        .join(", ")
}

#[must_use]
pub fn debug_tool_description() -> String {
    format!(
        "Run a B-Plus program under the stepping debugger (bpc debug) non-interactively. `script` is a newline-separated list of debugger commands ({commands}); `breakpoints` is a comma-separated source line list. Returns the debugger transcript, program output and runtime error location (file:line:column in function).",
        commands = repl_commands_summary()
    )
}

#[must_use]
pub fn layers_tool_description() -> String {
    format!(
        "Compile a B-Plus file through the strict pipeline and return every intermediate layer as text: {layers}.",
        layers = layers_summary()
    )
}
