use crate::context::Module;
use crate::support::{I64, PTR};
use bpc_hir::BuiltinFunction;

pub fn handles(kind: BuiltinFunction) -> bool {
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
            | BuiltinFunction::NetTcpListen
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
            | BuiltinFunction::CapNet
            | BuiltinFunction::CapFs
            | BuiltinFunction::CapGlobal
            | BuiltinFunction::CapFfi
            | BuiltinFunction::CapNetRaw
            | BuiltinFunction::CapNetLocal
            | BuiltinFunction::CapProc
            | BuiltinFunction::CsprngFill
    )
}

pub fn arg_is_ptr(kind: BuiltinFunction, index: usize) -> bool {
    match kind {
        BuiltinFunction::FileOpen
        | BuiltinFunction::FileSize
        | BuiltinFunction::FileExists
        | BuiltinFunction::FileRemove
        | BuiltinFunction::FileList
        | BuiltinFunction::FileMakeDir
        | BuiltinFunction::ReadFile
        | BuiltinFunction::CsprngFill => index == 0,
        BuiltinFunction::FileRead
        | BuiltinFunction::FileWrite
        | BuiltinFunction::NetSend
        | BuiltinFunction::NetRecv
        | BuiltinFunction::NetUdpRecvFrom
        | BuiltinFunction::NetUdpSendTo => index == 1,
        BuiltinFunction::WriteFile => index == 0 || index == 1,
        _ => false,
    }
}

pub fn returns_ptr(kind: BuiltinFunction) -> bool {
    matches!(kind, BuiltinFunction::ReadFile | BuiltinFunction::FileList)
}

pub fn param_types(kind: BuiltinFunction) -> Vec<&'static str> {
    match kind {
        BuiltinFunction::FileOpen | BuiltinFunction::CsprngFill => vec![PTR, I64],
        BuiltinFunction::FileRead
        | BuiltinFunction::FileWrite
        | BuiltinFunction::NetSend
        | BuiltinFunction::NetRecv
        | BuiltinFunction::NetUdpRecvFrom => vec![I64, PTR, I64],
        BuiltinFunction::FileSize
        | BuiltinFunction::FileExists
        | BuiltinFunction::FileRemove
        | BuiltinFunction::FileList
        | BuiltinFunction::FileMakeDir
        | BuiltinFunction::ReadFile => vec![PTR],
        BuiltinFunction::WriteFile => vec![PTR, PTR],
        BuiltinFunction::NetTcpListen
        | BuiltinFunction::NetTcpAccept
        | BuiltinFunction::NetTcpConnect
        | BuiltinFunction::NetClose
        | BuiltinFunction::NetUdpBind
        | BuiltinFunction::NetLocalPort
        | BuiltinFunction::FileClose => vec![I64],
        BuiltinFunction::NetTcpConnectTimeout
        | BuiltinFunction::NetSetTimeout
        | BuiltinFunction::NetSetNonblocking => vec![I64, I64],
        BuiltinFunction::NetUdpSendTo => vec![I64, PTR, I64, I64],
        _ => Vec::new(),
    }
}

fn is_cap(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::CapNet
            | BuiltinFunction::CapFs
            | BuiltinFunction::CapGlobal
            | BuiltinFunction::CapFfi
            | BuiltinFunction::CapNetRaw
            | BuiltinFunction::CapNetLocal
            | BuiltinFunction::CapProc
    )
}

pub fn define(kind: BuiltinFunction, module: &mut Module) -> String {
    if is_cap(kind) {
        return crate::runtime_mem::finish(
            kind,
            vec!["entry:".to_owned(), "  ret i64 0".to_owned()],
        );
    }
    let ret = if returns_ptr(kind) { PTR } else { I64 };
    let params = param_types(kind);
    let symbol = format!("bpc_c_{}", kind.name());
    let declaration = format!("declare {ret} @{symbol}({})", params.join(", "));
    module.require_extern(&symbol, &declaration);
    let args: Vec<String> = params
        .iter()
        .enumerate()
        .map(|(index, ty)| format!("{ty} %a{index}"))
        .collect();
    let lines = vec![
        "entry:".to_owned(),
        format!("  %result = call {ret} @{symbol}({})", args.join(", ")),
        format!("  ret {ret} %result"),
    ];
    crate::runtime_mem::finish(kind, lines)
}
