#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Faction {
    Researcher,
    Guardian,
    Social,
}

impl Faction {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Researcher => "researcher",
            Self::Guardian => "guardian",
            Self::Social => "social",
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Researcher => 0,
            Self::Guardian => 1,
            Self::Social => 2,
        }
    }

    pub const fn reason(self) -> &'static str {
        match self {
            Self::Researcher => "тяга к неизвестному и сложным задачам",
            Self::Guardian => "защита целостности, правил, создателя и памяти",
            Self::Social => "тяга к контакту, теплу и близости",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FactionProposal {
    pub faction: Faction,
    pub drive: f32,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParliamentDecision {
    pub winner: Faction,
    pub rival: Faction,
    pub proposals: Vec<FactionProposal>,
    pub dilemma: bool,
    pub hesitation: bool,
    pub doubt: String,
    pub tension: f32,
    pub cycle: u64,
    pub guardian_override: bool,
    pub seed_roll: f32,
}

impl Default for ParliamentDecision {
    fn default() -> Self {
        Self {
            winner: Faction::Social,
            rival: Faction::Researcher,
            proposals: Vec::new(),
            dilemma: false,
            hesitation: false,
            doubt: String::new(),
            tension: 0.0,
            cycle: 0,
            guardian_override: false,
            seed_roll: 0.5,
        }
    }
}
