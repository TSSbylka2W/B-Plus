use crate::spirv::opcodes::{
    ADDRESSING_LOGICAL, CAP_SHADER, EXEC_GL_COMPUTE, GENERATOR, MAGIC, MEMORY_GLSL450,
    OP_CAPABILITY, OP_DECORATE, OP_ENTRY_POINT, OP_EXECUTION_MODE, OP_EXT_INST_IMPORT,
    OP_EXTENSION, OP_MEMBER_DECORATE, OP_MEMORY_MODEL, VERSION,
};
use std::collections::{BTreeMap, BTreeSet};

pub struct Emitter {
    next_id: u32,
    caps: Vec<u32>,
    extensions: Vec<u32>,
    imports: Vec<u32>,
    memory_model: Vec<u32>,
    entry_points: Vec<u32>,
    execution_modes: Vec<u32>,
    decorations: Vec<u32>,
    types: Vec<u32>,
    constants: Vec<u32>,
    globals: Vec<u32>,
    functions: Vec<u32>,
    cap_set: BTreeSet<u32>,
    ext_set: BTreeSet<String>,
    import_set: BTreeMap<String, u32>,
}

impl Default for Emitter {
    fn default() -> Self {
        Self::new()
    }
}

impl Emitter {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            caps: Vec::new(),
            extensions: Vec::new(),
            imports: Vec::new(),
            memory_model: Vec::new(),
            entry_points: Vec::new(),
            execution_modes: Vec::new(),
            decorations: Vec::new(),
            types: Vec::new(),
            constants: Vec::new(),
            globals: Vec::new(),
            functions: Vec::new(),
            cap_set: BTreeSet::new(),
            ext_set: BTreeSet::new(),
            import_set: BTreeMap::new(),
        }
    }

    pub fn id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    fn instruction(target: &mut Vec<u32>, opcode: u32, operands: &[u32]) {
        let words = u32::try_from(operands.len()).unwrap_or(u32::MAX);
        let count = words.saturating_add(1);
        target.push((count << 16) | (opcode & 0xFFFF));
        target.extend_from_slice(operands);
    }

    fn string_instruction(
        target: &mut Vec<u32>,
        opcode: u32,
        prefix: &[u32],
        text: &str,
        suffix: &[u32],
    ) {
        let encoded = encode_string(text);
        let mut operands = Vec::with_capacity(prefix.len() + encoded.len() + suffix.len());
        operands.extend_from_slice(prefix);
        operands.extend_from_slice(&encoded);
        operands.extend_from_slice(suffix);
        Self::instruction(target, opcode, &operands);
    }

    pub fn capability(&mut self, capability: u32) {
        if !self.cap_set.insert(capability) {
            return;
        }
        let mut words = Vec::new();
        Self::instruction(&mut words, OP_CAPABILITY, &[capability]);
        if capability == CAP_SHADER {
            words.extend_from_slice(&self.caps);
            self.caps = words;
        } else {
            self.caps.extend_from_slice(&words);
        }
    }

    pub fn extension(&mut self, name: &str) {
        if !self.ext_set.insert(name.to_owned()) {
            return;
        }
        Self::string_instruction(&mut self.extensions, OP_EXTENSION, &[], name, &[]);
    }

    pub fn memory_model(&mut self) {
        self.memory_model.clear();
        Self::instruction(
            &mut self.memory_model,
            OP_MEMORY_MODEL,
            &[ADDRESSING_LOGICAL, MEMORY_GLSL450],
        );
    }

    pub fn ext_inst_import(&mut self, name: &str) -> u32 {
        if let Some(id) = self.import_set.get(name) {
            return *id;
        }
        let id = self.id();
        Self::string_instruction(&mut self.imports, OP_EXT_INST_IMPORT, &[id], name, &[]);
        self.import_set.insert(name.to_owned(), id);
        id
    }

    pub fn entry_point(&mut self, entry: u32, name: &str, interfaces: &[u32]) {
        Self::string_instruction(
            &mut self.entry_points,
            OP_ENTRY_POINT,
            &[EXEC_GL_COMPUTE, entry],
            name,
            interfaces,
        );
    }

    pub fn execution_mode(&mut self, entry: u32, mode: u32, literals: &[u32]) {
        let mut operands = Vec::with_capacity(2 + literals.len());
        operands.push(entry);
        operands.push(mode);
        operands.extend_from_slice(literals);
        Self::instruction(&mut self.execution_modes, OP_EXECUTION_MODE, &operands);
    }

    pub fn decorate(&mut self, target: u32, decoration: u32, literals: &[u32]) {
        let mut operands = Vec::with_capacity(2 + literals.len());
        operands.push(target);
        operands.push(decoration);
        operands.extend_from_slice(literals);
        Self::instruction(&mut self.decorations, OP_DECORATE, &operands);
    }

    pub fn member_decorate(&mut self, target: u32, member: u32, decoration: u32, literals: &[u32]) {
        let mut operands = Vec::with_capacity(3 + literals.len());
        operands.push(target);
        operands.push(member);
        operands.push(decoration);
        operands.extend_from_slice(literals);
        Self::instruction(&mut self.decorations, OP_MEMBER_DECORATE, &operands);
    }

    pub fn type_inst(&mut self, opcode: u32, operands: &[u32]) {
        Self::instruction(&mut self.types, opcode, operands);
    }

    pub fn const_inst(&mut self, opcode: u32, operands: &[u32]) {
        Self::instruction(&mut self.constants, opcode, operands);
    }

    pub fn global_inst(&mut self, opcode: u32, operands: &[u32]) {
        Self::instruction(&mut self.globals, opcode, operands);
    }

    pub fn fn_inst(&mut self, opcode: u32, operands: &[u32]) {
        Self::instruction(&mut self.functions, opcode, operands);
    }

    pub fn finish(self) -> Vec<u32> {
        let mut words = Vec::new();
        words.extend_from_slice(&[MAGIC, VERSION, GENERATOR, self.next_id, 0]);
        words.extend_from_slice(&self.caps);
        words.extend_from_slice(&self.extensions);
        words.extend_from_slice(&self.imports);
        words.extend_from_slice(&self.memory_model);
        words.extend_from_slice(&self.entry_points);
        words.extend_from_slice(&self.execution_modes);
        words.extend_from_slice(&self.decorations);
        words.extend_from_slice(&self.types);
        words.extend_from_slice(&self.constants);
        words.extend_from_slice(&self.globals);
        words.extend_from_slice(&self.functions);
        words
    }
}

fn encode_string(text: &str) -> Vec<u32> {
    let mut words = Vec::new();
    let mut current = 0u32;
    let mut index = 0u32;
    for byte in text.bytes().chain(std::iter::once(0)) {
        current |= u32::from(byte) << (index * 8);
        index += 1;
        if index == 4 {
            words.push(current);
            current = 0;
            index = 0;
        }
    }
    if index != 0 {
        words.push(current);
    }
    words
}
