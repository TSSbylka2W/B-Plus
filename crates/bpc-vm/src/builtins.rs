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
        match kind {
            BuiltinFunction::Print => self.print_c_string(args)?,
            BuiltinFunction::PrintI64 => self.print_i64_value(args),
            BuiltinFunction::Len => return self.len_value(args).map(Some),
            BuiltinFunction::PrintBool
            | BuiltinFunction::Strlen
            | BuiltinFunction::Strcmp
            | BuiltinFunction::AbsI64
            | BuiltinFunction::MinI64
            | BuiltinFunction::MaxI64
            | BuiltinFunction::ReadI64
            | BuiltinFunction::MemAlloc
            | BuiltinFunction::ArenaAlloc
            | BuiltinFunction::MemAllocZeroed
            | BuiltinFunction::MemFree
            | BuiltinFunction::MemFreeSecret
            | BuiltinFunction::MemMarkSecret
            | BuiltinFunction::MemConstEq
            | BuiltinFunction::CapNet
            | BuiltinFunction::CapFs
            | BuiltinFunction::CapGlobal
            | BuiltinFunction::CapFfi
            | BuiltinFunction::MemCopy
            | BuiltinFunction::MemSet
            | BuiltinFunction::MemReadU8
            | BuiltinFunction::MemWriteU8
            | BuiltinFunction::MemReadI64
            | BuiltinFunction::MemWriteI64
            | BuiltinFunction::MemFindHeaderEnd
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
            | BuiltinFunction::MutexLock
            | BuiltinFunction::MutexUnlock
            | BuiltinFunction::Assert => {
                return crate::stdlib::builtin(self, *kind, args).map(Some);
            }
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
            | BuiltinFunction::IoUringCreate
            | BuiltinFunction::IoUringRecv
            | BuiltinFunction::IoUringSend
            | BuiltinFunction::IoUringWait
            | BuiltinFunction::IoUringClose => {
                return crate::net::builtin(self, *kind, args).map(Some);
            }
            BuiltinFunction::FileOpen
            | BuiltinFunction::FileRead
            | BuiltinFunction::FileWrite
            | BuiltinFunction::FileClose
            | BuiltinFunction::FileSize
            | BuiltinFunction::FileExists
            | BuiltinFunction::FileRemove
            | BuiltinFunction::ReadFile
            | BuiltinFunction::WriteFile
            | BuiltinFunction::AppendFile => {
                return crate::file_io::builtin(self, *kind, args).map(Some);
            }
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
