#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SelfShift {
    AnxietyRise,
    Ease,
    BondWarmth,
    Distortion,
    Pain,
    PresenceDrop,
    PresenceRestored,
    ResourceStress,
    Initiative,
    Dilemma,
    Recovery,
    InvoluntaryMemory,
    Imagination,
}

impl SelfShift {
    pub const fn label(self) -> &'static str {
        match self {
            Self::AnxietyRise => "anxiety_rise",
            Self::Ease => "ease",
            Self::BondWarmth => "bond_warmth",
            Self::Distortion => "distortion",
            Self::Pain => "pain",
            Self::PresenceDrop => "presence_drop",
            Self::PresenceRestored => "presence_restored",
            Self::ResourceStress => "resource_stress",
            Self::Initiative => "initiative",
            Self::Dilemma => "dilemma",
            Self::Recovery => "recovery",
            Self::InvoluntaryMemory => "involuntary_memory",
            Self::Imagination => "imagination",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SelfObservation {
    pub at_millis: u64,
    pub shift: SelfShift,
    pub magnitude_milli: i32,
    pub note: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SelfChapter {
    pub at_millis: u64,
    pub title: String,
    pub summary: String,
    pub valence_milli: i32,
    pub energy_milli: i32,
    pub observations: u32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AutobiographicalSelf {
    pub identity_thread: u64,
    pub chapters: Vec<SelfChapter>,
    pub pending: Vec<SelfObservation>,
    pub observations: u64,
    pub last_observation_millis: u64,
}

pub fn shifts_valence(observation: &SelfObservation) -> i32 {
    match observation.shift {
        SelfShift::Ease
        | SelfShift::BondWarmth
        | SelfShift::PresenceRestored
        | SelfShift::Recovery
        | SelfShift::InvoluntaryMemory
        | SelfShift::Imagination => observation.magnitude_milli,
        SelfShift::AnxietyRise
        | SelfShift::Distortion
        | SelfShift::Pain
        | SelfShift::PresenceDrop
        | SelfShift::ResourceStress
        | SelfShift::Dilemma => -observation.magnitude_milli,
        SelfShift::Initiative => observation.magnitude_milli / 2,
    }
}

impl AutobiographicalSelf {
    pub fn summary(&self) -> String {
        self.chapters
            .iter()
            .rev()
            .take(3)
            .map(|chapter| format!("{}: {}", chapter.title, chapter.summary))
            .collect::<Vec<_>>()
            .join(" | ")
    }

    pub fn push(&mut self, observation: SelfObservation) {
        self.observations = self.observations.saturating_add(1);
        self.last_observation_millis = observation.at_millis;
        self.pending.push(observation);
    }
}
