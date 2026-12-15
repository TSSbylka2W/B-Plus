use crate::x64::Assembler;

pub const DESCRIPTOR_SIZE: u32 = 80;
pub const IAT_SIZE: u32 = 32;

const NAMES: [&[u8]; 4] = [b"GetStdHandle", b"WriteFile", b"ReadFile", b"ExitProcess"];

pub struct Imports {
    pub get_std_handle: usize,
    pub write_file: usize,
    pub read_file: usize,
    pub exit_process: usize,
    ilt: usize,
    pub descriptor: usize,
    dll: usize,
    names: [usize; 4],
}

impl Imports {
    pub fn new(asm: &mut Assembler) -> Self {
        Self {
            get_std_handle: asm.label(),
            write_file: asm.label(),
            read_file: asm.label(),
            exit_process: asm.label(),
            ilt: asm.label(),
            descriptor: asm.label(),
            dll: asm.label(),
            names: [asm.label(), asm.label(), asm.label(), asm.label()],
        }
    }

    fn slots(&self) -> [usize; 4] {
        [
            self.get_std_handle,
            self.write_file,
            self.read_file,
            self.exit_process,
        ]
    }

    pub fn emit(&self, asm: &mut Assembler) {
        asm.bind(self.ilt);
        for name in self.names {
            asm.address32(name);
            asm.data(&[0; 4]);
        }
        asm.data(&[0; 8]);
        for (slot, name) in self.slots().into_iter().zip(self.names) {
            asm.bind(slot);
            asm.address32(name);
            asm.data(&[0; 4]);
        }
        asm.bind(self.descriptor);
        asm.address32(self.ilt);
        asm.data(&[0; 4]);
        asm.data(&[0; 4]);
        asm.address32(self.dll);
        asm.address32(self.get_std_handle);
        asm.data(&[0; 60]);
        for (label, name) in self.names.iter().zip(NAMES.iter()) {
            asm.bind(*label);
            asm.data(&[0; 2]);
            asm.data(name);
            asm.data(&[0]);
            let length = name.len().saturating_add(3);
            let padded = length.saturating_add(1) & !1;
            asm.data(&vec![0; padded.saturating_sub(length)]);
        }
        asm.bind(self.dll);
        asm.data(b"kernel32.dll");
        asm.data(&[0]);
    }
}
