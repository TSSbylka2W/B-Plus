#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Capability {
    Net,
    NetRaw,
    NetLocal,
    Fs,
    Global,
    Ffi,
    Proc,
}

impl Capability {
    pub fn from_type_name(name: &str) -> Option<Self> {
        match name {
            "Net" => Some(Self::Net),
            "NetRaw" => Some(Self::NetRaw),
            "NetLocal" => Some(Self::NetLocal),
            "Fs" => Some(Self::Fs),
            "Global" => Some(Self::Global),
            "Ffi" => Some(Self::Ffi),
            "Proc" => Some(Self::Proc),
            _ => None,
        }
    }

    pub fn from_constructor(name: &str) -> Option<Self> {
        match name {
            "cap_net" => Some(Self::Net),
            "cap_net_raw" => Some(Self::NetRaw),
            "cap_net_local" => Some(Self::NetLocal),
            "cap_fs" => Some(Self::Fs),
            "cap_global" => Some(Self::Global),
            "cap_ffi" => Some(Self::Ffi),
            "cap_proc" => Some(Self::Proc),
            _ => None,
        }
    }

    pub fn from_effect(name: &str) -> Option<Self> {
        if name.starts_with("raw_net_") || name.starts_with("af_xdp_") || name.starts_with("rio_") {
            Some(Self::NetRaw)
        } else if name.starts_with("net_") || name.starts_with("io_uring_") {
            Some(Self::Net)
        } else if name.starts_with("file_")
            || matches!(
                name,
                "read_file" | "write_file" | "append_file" | "mmap_open" | "mmap_close"
            )
        {
            Some(Self::Fs)
        } else if matches!(name, "dll_open" | "dll_sym" | "c_call") {
            Some(Self::Ffi)
        } else if name.starts_with("proc_") || name == "exec_capture" {
            Some(Self::Proc)
        } else {
            None
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Net => "Net",
            Self::NetRaw => "NetRaw",
            Self::NetLocal => "NetLocal",
            Self::Fs => "Fs",
            Self::Global => "Global",
            Self::Ffi => "Ffi",
            Self::Proc => "Proc",
        }
    }

    pub const fn effect_label(self) -> &'static str {
        match self {
            Self::Net => "network operation",
            Self::NetRaw => "raw packet interception operation",
            Self::NetLocal => "local network operation",
            Self::Fs => "filesystem operation",
            Self::Global => "global state access",
            Self::Ffi => "FFI operation",
            Self::Proc => "process execution operation",
        }
    }
}
