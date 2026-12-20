use crate::event::LINE_SIZE;
use crate::x64::Assembler;
use bpc_hir::{FunctionId, GlobalId};
use bpc_mir::MirProgram;

pub struct Layout {
    functions: Vec<Option<usize>>,
    builtins: Vec<Option<usize>>,
    globals: Vec<usize>,
    strings: Vec<(Vec<u8>, usize)>,
    events: Vec<(Vec<usize>, usize)>,
    start: usize,
    read_event: usize,
    read_line: usize,
    read_byte: usize,
    line: usize,
    abort: usize,
    arith: usize,
    alloc: usize,
    heap_state: usize,
    cpu_features: usize,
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
            events: Vec::new(),
            start,
            read_event: asm.label(),
            read_line: asm.label(),
            read_byte: asm.label(),
            line: asm.label(),
            abort: asm.label(),
            arith: asm.label(),
            alloc: asm.label(),
            heap_state: asm.label(),
            cpu_features: asm.label(),
        }
    }

    pub fn cpu_features(&self) -> usize {
        self.cpu_features
    }

    pub fn start(&self) -> usize {
        self.start
    }

    pub fn read_event(&self) -> usize {
        self.read_event
    }

    pub fn read_line(&self) -> usize {
        self.read_line
    }

    pub fn read_byte(&self) -> usize {
        self.read_byte
    }

    pub fn line_buffer(&self) -> usize {
        self.line
    }

    pub fn abort(&self) -> usize {
        self.abort
    }

    pub fn arith(&self) -> usize {
        self.arith
    }

    pub fn alloc(&self) -> usize {
        self.alloc
    }

    pub fn heap_state(&self) -> usize {
        self.heap_state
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

    pub fn event_table(&mut self, asm: &mut Assembler, events: &[String]) -> (usize, u64) {
        let labels: Vec<usize> = events
            .iter()
            .map(|text| self.string_label(asm, text.as_bytes()))
            .collect();
        let count = u64::try_from(labels.len()).unwrap_or(0);
        if let Some((_, label)) = self.events.iter().find(|(known, _)| *known == labels) {
            return (*label, count);
        }
        let label = asm.label();
        self.events.push((labels, label));
        (label, count)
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
        self.bind_program_data(asm, program);
        for (labels, label) in &self.events {
            asm.bind(*label);
            for target in labels {
                asm.pointer64(*target);
            }
        }
        asm.bind(self.line);
        asm.data(&[0; LINE_SIZE]);
        asm.bind(self.heap_state);
        asm.data(&[0; 16]);
    }

    pub fn bind_freestanding_data(&self, asm: &mut Assembler, program: &MirProgram) {
        self.bind_program_data(asm, program);
    }

    fn bind_program_data(&self, asm: &mut Assembler, program: &MirProgram) {
        for (text, label) in &self.strings {
            asm.bind(*label);
            asm.data(text);
            asm.data(&[0]);
        }
        for (global, label) in program.globals.iter().zip(self.globals.iter()) {
            asm.bind(*label);
            let bytes = usize::try_from(global.bytes).unwrap_or(0).max(1);
            asm.data(&vec![0; bytes]);
        }
        asm.bind(self.cpu_features);
        asm.data(&[0; 8]);
    }
}
