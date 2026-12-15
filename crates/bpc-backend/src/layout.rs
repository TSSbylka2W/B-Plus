use crate::x64::Assembler;
use bpc_hir::{FunctionId, GlobalId};
use bpc_mir::MirProgram;

pub struct Layout {
    functions: Vec<Option<usize>>,
    builtins: Vec<Option<usize>>,
    globals: Vec<usize>,
    strings: Vec<(Vec<u8>, usize)>,
    start: usize,
}

impl Layout {
    pub fn new(program: &MirProgram, asm: &mut Assembler) -> Self {
        let mut count = program.functions.len();
        for function in &program.functions {
            count = count.max(function.id.index().saturating_add(1));
        }
        for (id, _) in &program.builtins {
            count = count.max(id.index().saturating_add(1));
        }
        let mut functions = vec![None; count];
        for function in &program.functions {
            if let Some(slot) = functions.get_mut(function.id.index()) {
                *slot = Some(asm.label());
            }
        }
        let mut builtins = vec![None; count];
        for (id, _) in &program.builtins {
            if let Some(slot) = builtins.get_mut(id.index()) {
                *slot = Some(asm.label());
            }
        }
        let globals = program.globals.iter().map(|_| asm.label()).collect();
        let start = asm.label();
        Self {
            functions,
            builtins,
            globals,
            strings: Vec::new(),
            start,
        }
    }

    pub fn start(&self) -> usize {
        self.start
    }

    pub fn code_label(&self, id: FunctionId) -> Option<usize> {
        self.functions
            .get(id.index())
            .copied()
            .flatten()
            .or_else(|| self.builtins.get(id.index()).copied().flatten())
    }

    pub fn builtin_label(&self, id: FunctionId) -> Option<usize> {
        self.builtins.get(id.index()).copied().flatten()
    }

    pub fn global_label(&self, id: GlobalId) -> Option<usize> {
        self.globals.get(id.index()).copied()
    }

    pub fn string_label(&mut self, asm: &mut Assembler, bytes: &[u8]) -> usize {
        if let Some((_, label)) = self.strings.iter().find(|(text, _)| text == bytes) {
            return *label;
        }
        let label = asm.label();
        self.strings.push((bytes.to_vec(), label));
        label
    }

    pub fn bind_data(&self, asm: &mut Assembler, program: &MirProgram) {
        for (text, label) in &self.strings {
            asm.bind(*label);
            asm.data(text);
            asm.data(&[0]);
        }
        for (global, label) in program.globals.iter().zip(self.globals.iter()) {
            asm.bind(*label);
            let words = usize::try_from(global.words).unwrap_or(0);
            asm.data(&vec![0; words.saturating_mul(8)]);
        }
    }
}
