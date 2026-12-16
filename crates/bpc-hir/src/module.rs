use crate::expr::HirExpr;
use crate::ids::{EnumId, FunctionId, GlobalId, LocalId, StateId, StructId};
use crate::stmt::{HirBlock, HirStmt};
use bpc_diagnostics::ByteSpan;
use bpc_resolver::DefId;
use bpc_typecheck::{LayoutEngine, Ty};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirProgram {
    pub structs: Vec<HirStruct>,
    pub enums: Vec<HirEnum>,
    pub functions: Vec<HirFunction>,
    pub globals: Vec<HirGlobal>,
    pub states: Vec<HirState>,
    pub entries: Vec<HirEntry>,
    pub fires: Vec<HirFire>,
    pub pipelines: Vec<HirPipeline>,
    pub layouts: LayoutEngine,
}

impl HirProgram {
    pub fn function(&self, id: FunctionId) -> Option<&HirFunction> {
        self.functions.get(id.index())
    }

    pub fn global(&self, id: GlobalId) -> Option<&HirGlobal> {
        self.globals.get(id.index())
    }

    pub fn local(function: &HirFunction, id: LocalId) -> Option<&HirLocal> {
        function.locals.get(id.index())
    }

    pub fn struct_item(&self, id: StructId) -> Option<&HirStruct> {
        self.structs.get(id.index())
    }

    pub fn enum_item(&self, id: EnumId) -> Option<&HirEnum> {
        self.enums.get(id.index())
    }

    pub fn state(&self, id: StateId) -> Option<&HirState> {
        self.states.get(id.index())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirStruct {
    pub id: StructId,
    pub def: DefId,
    pub name: String,
    pub fields: Vec<HirField>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirField {
    pub name: String,
    pub ty: Ty,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirEnum {
    pub id: EnumId,
    pub def: DefId,
    pub name: String,
    pub variants: Vec<HirVariant>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirVariant {
    pub name: String,
    pub def: DefId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuiltinFunction {
    Print,
    PrintI64,
    PrintBool,
    Len,
    Strlen,
    Strcmp,
    AbsI64,
    MinI64,
    MaxI64,
    NetTcpListen,
    NetTcpAccept,
    NetTcpConnect,
    NetSend,
    NetRecv,
    NetClose,
    NetUdpBind,
    NetLocalPort,
    NetUdpSendTo,
    NetUdpRecvFrom,
    NetSetNonblocking,
    FileOpen,
    FileRead,
    FileWrite,
    FileClose,
    FileSize,
    FileExists,
    FileRemove,
    ReadFile,
    WriteFile,
    AppendFile,
}

impl BuiltinFunction {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "print" => Some(Self::Print),
            "print_i64" => Some(Self::PrintI64),
            "print_bool" => Some(Self::PrintBool),
            "len" => Some(Self::Len),
            "strlen" => Some(Self::Strlen),
            "strcmp" => Some(Self::Strcmp),
            "abs_i64" => Some(Self::AbsI64),
            "min_i64" => Some(Self::MinI64),
            "max_i64" => Some(Self::MaxI64),
            "net_tcp_listen" => Some(Self::NetTcpListen),
            "net_tcp_accept" => Some(Self::NetTcpAccept),
            "net_tcp_connect" => Some(Self::NetTcpConnect),
            "net_send" => Some(Self::NetSend),
            "net_recv" => Some(Self::NetRecv),
            "net_close" => Some(Self::NetClose),
            "net_udp_bind" => Some(Self::NetUdpBind),
            "net_local_port" => Some(Self::NetLocalPort),
            "net_udp_send_to" => Some(Self::NetUdpSendTo),
            "net_udp_recv_from" => Some(Self::NetUdpRecvFrom),
            "net_set_nonblocking" => Some(Self::NetSetNonblocking),
            "file_open" => Some(Self::FileOpen),
            "file_read" => Some(Self::FileRead),
            "file_write" => Some(Self::FileWrite),
            "file_close" => Some(Self::FileClose),
            "file_size" => Some(Self::FileSize),
            "file_exists" => Some(Self::FileExists),
            "file_remove" => Some(Self::FileRemove),
            "read_file" => Some(Self::ReadFile),
            "write_file" => Some(Self::WriteFile),
            "append_file" => Some(Self::AppendFile),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Print => "print",
            Self::PrintI64 => "print_i64",
            Self::PrintBool => "print_bool",
            Self::Len => "len",
            Self::Strlen => "strlen",
            Self::Strcmp => "strcmp",
            Self::AbsI64 => "abs_i64",
            Self::MinI64 => "min_i64",
            Self::MaxI64 => "max_i64",
            Self::NetTcpListen => "net_tcp_listen",
            Self::NetTcpAccept => "net_tcp_accept",
            Self::NetTcpConnect => "net_tcp_connect",
            Self::NetSend => "net_send",
            Self::NetRecv => "net_recv",
            Self::NetClose => "net_close",
            Self::NetUdpBind => "net_udp_bind",
            Self::NetLocalPort => "net_local_port",
            Self::NetUdpSendTo => "net_udp_send_to",
            Self::NetUdpRecvFrom => "net_udp_recv_from",
            Self::NetSetNonblocking => "net_set_nonblocking",
            Self::FileOpen => "file_open",
            Self::FileRead => "file_read",
            Self::FileWrite => "file_write",
            Self::FileClose => "file_close",
            Self::FileSize => "file_size",
            Self::FileExists => "file_exists",
            Self::FileRemove => "file_remove",
            Self::ReadFile => "read_file",
            Self::WriteFile => "write_file",
            Self::AppendFile => "append_file",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HirFunctionKind {
    Builtin(BuiltinFunction),
    User,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirFunction {
    pub id: FunctionId,
    pub def: DefId,
    pub name: String,
    pub kind: HirFunctionKind,
    pub params: Vec<LocalId>,
    pub return_type: Ty,
    pub locals: Vec<HirLocal>,
    pub body: HirBlock,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirLocal {
    pub id: LocalId,
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirGlobal {
    pub id: GlobalId,
    pub def: DefId,
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub init: Option<HirExpr>,
    pub locals: Vec<HirLocal>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirState {
    pub id: StateId,
    pub def: DefId,
    pub name: String,
    pub variables: Vec<GlobalId>,
    pub entries: Vec<HirBlock>,
    pub exits: Vec<HirBlock>,
    pub transitions: Vec<HirTransition>,
    pub locals: Vec<HirLocal>,
    pub span: ByteSpan,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HirStateTarget {
    SelfState,
    State(StateId),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirTransition {
    pub event: String,
    pub event_def: Option<DefId>,
    pub guard: Option<HirExpr>,
    pub target: HirStateTarget,
    pub body: Option<HirBlock>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirEntry {
    pub def: DefId,
    pub name: String,
    pub body: HirBlock,
    pub locals: Vec<HirLocal>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirFire {
    pub event: String,
    pub event_def: Option<DefId>,
    pub args: Vec<HirExpr>,
    pub locals: Vec<HirLocal>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirPipeline {
    pub def: DefId,
    pub name: String,
    pub resources: Vec<HirPipelineResource>,
    pub passes: Vec<HirPipelinePass>,
    pub locals: Vec<HirLocal>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirPipelineResource {
    pub name: String,
    pub statements: Vec<HirStmt>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirPipelinePass {
    pub name: String,
    pub statements: Vec<HirStmt>,
}
