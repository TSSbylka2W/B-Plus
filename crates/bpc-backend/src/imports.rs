use crate::x64::Assembler;

pub const DESCRIPTOR_SIZE: u32 = 60;
pub const IAT_SIZE: u32 = 136;

const NAMES: [&[u8]; 17] = [
    b"GetStdHandle",
    b"WriteFile",
    b"ReadFile",
    b"ExitProcess",
    b"WSAStartup",
    b"socket",
    b"bind",
    b"listen",
    b"accept",
    b"connect",
    b"send",
    b"recv",
    b"sendto",
    b"recvfrom",
    b"closesocket",
    b"ioctlsocket",
    b"getsockname",
];

pub struct Imports {
    pub get_std_handle: usize,
    pub write_file: usize,
    pub read_file: usize,
    pub exit_process: usize,
    pub wsa_startup: usize,
    pub socket: usize,
    pub bind: usize,
    pub listen: usize,
    pub accept: usize,
    pub connect: usize,
    pub send: usize,
    pub recv: usize,
    pub sendto: usize,
    pub recvfrom: usize,
    pub closesocket: usize,
    pub ioctlsocket: usize,
    pub getsockname: usize,
    ilt: usize,
    ws_ilt: usize,
    pub descriptor: usize,
    dll: usize,
    ws_dll: usize,
    names: [usize; 17],
}

impl Imports {
    pub fn new(asm: &mut Assembler) -> Self {
        Self {
            get_std_handle: asm.label(),
            write_file: asm.label(),
            read_file: asm.label(),
            exit_process: asm.label(),
            wsa_startup: asm.label(),
            socket: asm.label(),
            bind: asm.label(),
            listen: asm.label(),
            accept: asm.label(),
            connect: asm.label(),
            send: asm.label(),
            recv: asm.label(),
            sendto: asm.label(),
            recvfrom: asm.label(),
            closesocket: asm.label(),
            ioctlsocket: asm.label(),
            getsockname: asm.label(),
            ilt: asm.label(),
            ws_ilt: asm.label(),
            descriptor: asm.label(),
            dll: asm.label(),
            ws_dll: asm.label(),
            names: std::array::from_fn(|_| asm.label()),
        }
    }

    fn slots(&self) -> [usize; 17] {
        [
            self.get_std_handle,
            self.write_file,
            self.read_file,
            self.exit_process,
            self.wsa_startup,
            self.socket,
            self.bind,
            self.listen,
            self.accept,
            self.connect,
            self.send,
            self.recv,
            self.sendto,
            self.recvfrom,
            self.closesocket,
            self.ioctlsocket,
            self.getsockname,
        ]
    }

    pub fn emit(&self, asm: &mut Assembler) {
        asm.bind(self.ilt);
        for name in &self.names[..4] {
            asm.address32(*name);
            asm.data(&[0; 4]);
        }
        asm.data(&[0; 8]);
        asm.bind(self.ws_ilt);
        for name in &self.names[4..] {
            asm.address32(*name);
            asm.data(&[0; 4]);
        }
        asm.data(&[0; 8]);
        for (slot, name) in self.slots().into_iter().zip(self.names) {
            asm.bind(slot);
            asm.address32(name);
            asm.data(&[0; 4]);
        }
        asm.bind(self.descriptor);
        Self::descriptor_entry(asm, self.ilt, self.dll, self.get_std_handle);
        Self::descriptor_entry(asm, self.ws_ilt, self.ws_dll, self.wsa_startup);
        asm.data(&[0; 20]);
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
        asm.bind(self.ws_dll);
        asm.data(b"ws2_32.dll");
        asm.data(&[0]);
    }

    fn descriptor_entry(asm: &mut Assembler, ilt: usize, dll: usize, first: usize) {
        asm.address32(ilt);
        asm.data(&[0; 4]);
        asm.data(&[0; 4]);
        asm.address32(dll);
        asm.address32(first);
    }
}
