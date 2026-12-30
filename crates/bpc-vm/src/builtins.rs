use crate::error::VmError;
use crate::exec::Vm;
use bpc_hir::{BuiltinFunction, FunctionId};

impl Vm<'_> {
    pub fn builtin(&mut self, id: FunctionId, args: &[u64]) -> Result<Option<u64>, VmError> {
        let Some((_, kind)) = self
            .program
            .builtins
            .iter()
            .find(|(builtin, _)| *builtin == id)
        else {
            return Ok(None);
        };
        if kind.is_test_control() {
            return crate::services::test_builtin(self, *kind, args).map(Some);
        }
        if crate::system::is_system_builtin(*kind) {
            return crate::system::builtin(self, *kind, args).map(Some);
        }
        if is_stdlib_builtin(*kind) {
            return crate::stdlib::builtin(self, *kind, args).map(Some);
        }
        if is_net_builtin(*kind) {
            if self.services.net_mock {
                return Ok(Some(crate::services::mock_net(*kind)));
            }
            return crate::net::builtin(self, *kind, args).map(Some);
        }
        if is_file_builtin(*kind) {
            if self.services.fs_mem {
                return crate::services_fs::builtin(self, *kind, args).map(Some);
            }
            return crate::file_io::builtin(self, *kind, args).map(Some);
        }
        if matches!(kind, BuiltinFunction::ProcExecCapture) {
            return crate::proc_io::builtin(self, *kind, args).map(Some);
        }
        match kind {
            BuiltinFunction::Print => self.print_c_string(args)?,
            BuiltinFunction::PrintI64 => self.print_i64_value(args),
            BuiltinFunction::Len => return self.len_value(args).map(Some),
            _ => return Err(crate::hardware::unavailable(*kind)),
        }
        Ok(Some(0))
    }

    fn print_c_string(&mut self, args: &[u64]) -> Result<(), VmError> {
        let address = args.first().copied().unwrap_or(0);
        let bytes = self.memory.c_string(address)?;
        self.output.extend_from_slice(&bytes);
        if bytes.last() != Some(&b'\n') {
            self.output.push(b'\n');
        }
        Ok(())
    }

    fn print_i64_value(&mut self, args: &[u64]) {
        let value = args.first().copied().unwrap_or(0);
        let text = value.cast_signed().to_string();
        self.output.extend_from_slice(text.as_bytes());
        self.output.push(b'\n');
    }

    fn len_value(&mut self, args: &[u64]) -> Result<u64, VmError> {
        let address = args.first().copied().unwrap_or(0);
        self.memory.load(address.saturating_add(8))
    }
}

fn is_stdlib_builtin(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::PrintBool
            | BuiltinFunction::Strlen
            | BuiltinFunction::Strcmp
            | BuiltinFunction::AbsI64
            | BuiltinFunction::CtzI64
            | BuiltinFunction::MinI64
            | BuiltinFunction::MaxI64
            | BuiltinFunction::CheckedAddI64
            | BuiltinFunction::CheckedAddI64Ok
            | BuiltinFunction::CheckedMulI64
            | BuiltinFunction::CheckedMulI64Ok
            | BuiltinFunction::SaturatingAddI64
            | BuiltinFunction::SaturatingMulI64
            | BuiltinFunction::ReadI64
            | BuiltinFunction::ReadLine
            | BuiltinFunction::MemAlloc
            | BuiltinFunction::ArenaAlloc
            | BuiltinFunction::MemAllocZeroed
            | BuiltinFunction::MemFree
            | BuiltinFunction::MemFreeSecret
            | BuiltinFunction::MemMarkSecret
            | BuiltinFunction::MemConstEq
            | BuiltinFunction::SecretEqCt
            | BuiltinFunction::CapNet
            | BuiltinFunction::CapNetRaw
            | BuiltinFunction::CapNetLocal
            | BuiltinFunction::CapFs
            | BuiltinFunction::CapGlobal
            | BuiltinFunction::CapFfi
            | BuiltinFunction::CapProc
            | BuiltinFunction::SanitizeString
            | BuiltinFunction::SanitizeI64
            | BuiltinFunction::CsprngFill
            | BuiltinFunction::MemCopy
            | BuiltinFunction::MemSet
            | BuiltinFunction::MemReadU8
            | BuiltinFunction::MemWriteU8
            | BuiltinFunction::MemReadI64
            | BuiltinFunction::MemWriteI64
            | BuiltinFunction::MemFindHeaderEnd
            | BuiltinFunction::TaintSliceChecked
            | BuiltinFunction::NonceConsume
            | BuiltinFunction::MemFindPattern
            | BuiltinFunction::StrFindByte
            | BuiltinFunction::MemChecksum32
            | BuiltinFunction::PinCurrentThread
            | BuiltinFunction::MonotonicMs
            | BuiltinFunction::StrConcat
            | BuiltinFunction::I64ToString
            | BuiltinFunction::DllOpen
            | BuiltinFunction::DllSym
            | BuiltinFunction::CCall
            | BuiltinFunction::ThreadSpawn
            | BuiltinFunction::ThreadJoin
            | BuiltinFunction::FuncAddr
            | BuiltinFunction::AtomicLoad
            | BuiltinFunction::AtomicStore
            | BuiltinFunction::AtomicAdd
            | BuiltinFunction::AtomicCas
            | BuiltinFunction::AtomicFence
            | BuiltinFunction::CpuPause
            | BuiltinFunction::MutexLock
            | BuiltinFunction::MutexUnlock
            | BuiltinFunction::MutexRank
            | BuiltinFunction::FutexWait
            | BuiltinFunction::FutexWake
            | BuiltinFunction::Assert
    )
}

fn is_net_builtin(kind: BuiltinFunction) -> bool {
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
            | BuiltinFunction::RawNetOpen
            | BuiltinFunction::RawNetRecv
            | BuiltinFunction::RawNetSend
            | BuiltinFunction::RawNetClose
            | BuiltinFunction::AfXdpOpen
            | BuiltinFunction::AfXdpRecv
            | BuiltinFunction::AfXdpSend
            | BuiltinFunction::AfXdpClose
            | BuiltinFunction::RioOpen
            | BuiltinFunction::RioRecv
            | BuiltinFunction::RioSend
            | BuiltinFunction::RioWait
            | BuiltinFunction::RioClose
            | BuiltinFunction::NetIocpCreate
            | BuiltinFunction::NetIocpAssociate
            | BuiltinFunction::NetIocpRecv
            | BuiltinFunction::NetIocpSend
            | BuiltinFunction::NetIocpWait
            | BuiltinFunction::IoUringCreate
            | BuiltinFunction::IoUringRecv
            | BuiltinFunction::IoUringSend
            | BuiltinFunction::IoUringWait
            | BuiltinFunction::IoUringClose
    )
}

fn is_file_builtin(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::FileOpen
            | BuiltinFunction::FileRead
            | BuiltinFunction::FileWrite
            | BuiltinFunction::FileClose
            | BuiltinFunction::FileSize
            | BuiltinFunction::FileExists
            | BuiltinFunction::FileRemove
            | BuiltinFunction::FileList
            | BuiltinFunction::FileMakeDir
            | BuiltinFunction::ReadFile
            | BuiltinFunction::WriteFile
            | BuiltinFunction::AppendFile
    )
}
