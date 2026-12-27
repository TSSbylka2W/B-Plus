#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Service {
    Clock,
    Fs,
    Net,
    Random,
    Stdio,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ProviderSpec {
    ClockFixed(u64),
    ClockManual,
    FsMem,
    LegacyCapability(String),
    NetMock,
    RandomFixed(u64),
    StdioCapture,
}

impl ProviderSpec {
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        match trimmed {
            "Clock.Manual" => Some(Self::ClockManual),
            "Fs.Mem" | "Fs" => Some(Self::FsMem),
            "Net.Mock" | "Net" => Some(Self::NetMock),
            "Stdio.Capture" => Some(Self::StdioCapture),
            "Clock.Fixed" => Some(Self::ClockFixed(0)),
            "Random.Fixed" => Some(Self::RandomFixed(0)),
            "NetRaw" | "NetLocal" | "Global" | "Ffi" | "Proc" => {
                Some(Self::LegacyCapability(trimmed.to_owned()))
            }
            _ => Self::parse_parameterized(trimmed),
        }
    }

    fn parse_parameterized(raw: &str) -> Option<Self> {
        let (head, rest) = raw.split_once('(')?;
        let digits = rest.strip_suffix(')')?;
        let value = digits.parse::<u64>().ok()?;
        match head {
            "Clock.Fixed" => Some(Self::ClockFixed(value)),
            "Random.Fixed" => Some(Self::RandomFixed(value)),
            _ => None,
        }
    }

    pub fn canonical(&self) -> String {
        match self {
            Self::ClockFixed(value) => format!("Clock.Fixed({value})"),
            Self::ClockManual => "Clock.Manual".to_owned(),
            Self::FsMem => "Fs.Mem".to_owned(),
            Self::LegacyCapability(name) => name.clone(),
            Self::NetMock => "Net.Mock".to_owned(),
            Self::RandomFixed(seed) => format!("Random.Fixed({seed})"),
            Self::StdioCapture => "Stdio.Capture".to_owned(),
        }
    }

    pub fn service(&self) -> Option<Service> {
        match self {
            Self::ClockFixed(_) | Self::ClockManual => Some(Service::Clock),
            Self::FsMem => Some(Service::Fs),
            Self::LegacyCapability(_) => None,
            Self::NetMock => Some(Service::Net),
            Self::RandomFixed(_) => Some(Service::Random),
            Self::StdioCapture => Some(Service::Stdio),
        }
    }

    pub fn covers_capability(&self, capability: &str) -> bool {
        match self {
            Self::FsMem => capability == "Fs",
            Self::LegacyCapability(name) => name == capability,
            Self::NetMock => matches!(capability, "Net" | "NetLocal"),
            _ => false,
        }
    }
}
