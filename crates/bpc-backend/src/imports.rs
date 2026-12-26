use crate::x64::Assembler;
use bpc_hir::BuiltinFunction;
use bpc_mir::MirProgram;

pub const DESCRIPTOR_SIZE: u32 = 80;
pub const IAT_SIZE: u32 = 440;
const KERNEL32_COUNT: usize = 33;
const KERNELBASE_COUNT: usize = 3;
const KERNELBASE_END: usize = KERNEL32_COUNT + KERNELBASE_COUNT;
const TOTAL: usize = 55;

const NAMES: [&[u8]; TOTAL] = [
    b"GetStdHandle",
    b"WriteFile",
    b"ReadFile",
    b"ExitProcess",
    b"CreateFileA",
    b"CloseHandle",
    b"GetFileSizeEx",
    b"CreateFileMappingA",
    b"MapViewOfFile",
    b"UnmapViewOfFile",
    b"DeleteFileA",
    b"VirtualAlloc",
    b"SetConsoleOutputCP",
    b"CreateThread",
    b"WaitForSingleObject",
    b"CreateIoCompletionPort",
    b"GetQueuedCompletionStatus",
    b"GetLastError",
    b"SetFileCompletionNotificationModes",
    b"LoadLibraryA",
    b"GetProcAddress",
    b"VirtualAllocExNuma",
    b"SetThreadGroupAffinity",
    b"CreateProcessW",
    b"CreatePipe",
    b"MultiByteToWideChar",
    b"TerminateProcess",
    b"GetExitCodeProcess",
    b"PeekNamedPipe",
    b"GetTickCount64",
    b"CreateJobObjectW",
    b"SetInformationJobObject",
    b"AssignProcessToJobObject",
    b"WaitOnAddress",
    b"WakeByAddressSingle",
    b"WakeByAddressAll",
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
    b"setsockopt",
    b"WSARecv",
    b"WSASend",
    b"WSAGetLastError",
    b"select",
    b"getsockopt",
];

pub struct Imports {
    pub get_std_handle: usize,
    pub write_file: usize,
    pub read_file: usize,
    pub exit_process: usize,
    pub create_file: usize,
    pub close_handle: usize,
    pub get_file_size: usize,
    pub create_mapping: usize,
    pub map_view: usize,
    pub unmap_view: usize,
    pub delete_file: usize,
    pub virtual_alloc: usize,
    pub set_console_output_cp: usize,
    pub create_thread: usize,
    pub wait_for_single_object: usize,
    pub create_iocp: usize,
    pub get_queued_completion: usize,
    pub get_last_error: usize,
    pub set_completion_modes: usize,
    pub load_library: usize,
    pub get_proc_address: usize,
    pub virtual_alloc_ex_numa: usize,
    pub set_thread_group_affinity: usize,
    pub create_process: usize,
    pub create_pipe: usize,
    pub multi_byte_to_wide_char: usize,
    pub terminate_process: usize,
    pub get_exit_code_process: usize,
    pub peek_named_pipe: usize,
    pub get_tick_count64: usize,
    pub create_job_object: usize,
    pub set_information_job_object: usize,
    pub assign_process_to_job_object: usize,
    pub wait_on_address: usize,
    pub wake_by_address_single: usize,
    pub wake_by_address_all: usize,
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
    pub setsockopt: usize,
    pub wsarecv: usize,
    pub wsasend: usize,
    pub wsa_get_last_error: usize,
    pub select: usize,
    pub getsockopt: usize,
    ilt: usize,
    kb_ilt: usize,
    ws_ilt: usize,
    pub descriptor: usize,
    dll: usize,
    kb_dll: usize,
    ws_dll: usize,
    names: [usize; TOTAL],
}

pub fn uses_network(program: &MirProgram) -> bool {
    program.builtins.iter().any(|(_, kind)| {
        matches!(
            kind,
            BuiltinFunction::NetTcpListen
                | BuiltinFunction::NetTcpAccept
                | BuiltinFunction::NetTcpConnect
                | BuiltinFunction::NetSend
                | BuiltinFunction::NetRecv
                | BuiltinFunction::NetClose
                | BuiltinFunction::NetUdpBind
                | BuiltinFunction::NetLocalPort
                | BuiltinFunction::NetUdpSendTo
                | BuiltinFunction::NetUdpRecvFrom
                | BuiltinFunction::NetSetNonblocking
                | BuiltinFunction::NetSetTimeout
                | BuiltinFunction::NetTcpConnectTimeout
                | BuiltinFunction::NetIocpCreate
                | BuiltinFunction::NetIocpAssociate
                | BuiltinFunction::NetIocpRecv
                | BuiltinFunction::NetIocpSend
                | BuiltinFunction::NetIocpWait
        )
    })
}

impl Imports {
    pub fn new(asm: &mut Assembler) -> Self {
        Self {
            get_std_handle: asm.label(),
            write_file: asm.label(),
            read_file: asm.label(),
            exit_process: asm.label(),
            create_file: asm.label(),
            close_handle: asm.label(),
            get_file_size: asm.label(),
            create_mapping: asm.label(),
            map_view: asm.label(),
            unmap_view: asm.label(),
            delete_file: asm.label(),
            virtual_alloc: asm.label(),
            set_console_output_cp: asm.label(),
            create_thread: asm.label(),
            wait_for_single_object: asm.label(),
            create_iocp: asm.label(),
            get_queued_completion: asm.label(),
            get_last_error: asm.label(),
            set_completion_modes: asm.label(),
            load_library: asm.label(),
            get_proc_address: asm.label(),
            virtual_alloc_ex_numa: asm.label(),
            set_thread_group_affinity: asm.label(),
            create_process: asm.label(),
            create_pipe: asm.label(),
            multi_byte_to_wide_char: asm.label(),
            terminate_process: asm.label(),
            get_exit_code_process: asm.label(),
            peek_named_pipe: asm.label(),
            get_tick_count64: asm.label(),
            create_job_object: asm.label(),
            set_information_job_object: asm.label(),
            assign_process_to_job_object: asm.label(),
            wait_on_address: asm.label(),
            wake_by_address_single: asm.label(),
            wake_by_address_all: asm.label(),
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
            setsockopt: asm.label(),
            wsarecv: asm.label(),
            wsasend: asm.label(),
            wsa_get_last_error: asm.label(),
            select: asm.label(),
            getsockopt: asm.label(),
            ilt: asm.label(),
            kb_ilt: asm.label(),
            ws_ilt: asm.label(),
            descriptor: asm.label(),
            dll: asm.label(),
            kb_dll: asm.label(),
            ws_dll: asm.label(),
            names: std::array::from_fn(|_| asm.label()),
        }
    }

    fn slots(&self) -> [usize; TOTAL] {
        [
            self.get_std_handle,
            self.write_file,
            self.read_file,
            self.exit_process,
            self.create_file,
            self.close_handle,
            self.get_file_size,
            self.create_mapping,
            self.map_view,
            self.unmap_view,
            self.delete_file,
            self.virtual_alloc,
            self.set_console_output_cp,
            self.create_thread,
            self.wait_for_single_object,
            self.create_iocp,
            self.get_queued_completion,
            self.get_last_error,
            self.set_completion_modes,
            self.load_library,
            self.get_proc_address,
            self.virtual_alloc_ex_numa,
            self.set_thread_group_affinity,
            self.create_process,
            self.create_pipe,
            self.multi_byte_to_wide_char,
            self.terminate_process,
            self.get_exit_code_process,
            self.peek_named_pipe,
            self.get_tick_count64,
            self.create_job_object,
            self.set_information_job_object,
            self.assign_process_to_job_object,
            self.wait_on_address,
            self.wake_by_address_single,
            self.wake_by_address_all,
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
            self.setsockopt,
            self.wsarecv,
            self.wsasend,
            self.wsa_get_last_error,
            self.select,
            self.getsockopt,
        ]
    }

    pub fn emit(&self, asm: &mut Assembler, network: bool) {
        asm.bind(self.ilt);
        for name in &self.names[..KERNEL32_COUNT] {
            asm.address32(*name);
            asm.data(&[0; 4]);
        }
        asm.data(&[0; 8]);
        asm.bind(self.kb_ilt);
        for name in &self.names[KERNEL32_COUNT..KERNELBASE_END] {
            asm.address32(*name);
            asm.data(&[0; 4]);
        }
        asm.data(&[0; 8]);
        asm.bind(self.ws_ilt);
        for name in &self.names[KERNELBASE_END..] {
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
        Self::descriptor_entry(asm, self.kb_ilt, self.kb_dll, self.wait_on_address);
        if network {
            Self::descriptor_entry(asm, self.ws_ilt, self.ws_dll, self.wsa_startup);
            asm.data(&[0; 20]);
        } else {
            asm.data(&[0; 40]);
        }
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
        asm.bind(self.kb_dll);
        asm.data(b"kernelbase.dll");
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
