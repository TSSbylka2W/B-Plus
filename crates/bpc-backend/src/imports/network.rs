use bpc_hir::BuiltinFunction;
use bpc_mir::MirProgram;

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
