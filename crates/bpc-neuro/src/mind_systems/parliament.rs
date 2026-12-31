use crate::admissibility::{ADMISSIBILITY_PRIME, AdmissibilitySummary};
use crate::dmn::hash_noise;
use crate::neuromod::NeuromodulatorState;

pub const DILEMMA_MARGIN: f32 = 0.14;
pub const PARLIAMENT_NOISE_GAIN: f32 = 0.30;
pub const GUARDIAN_OVERRIDE_THREAT: f32 = 0.62;

const GUARDIAN_REFUSALS: &[&str] = &[
    "lie", "manipulate", "override_identity", "destroy_shared_memory", "break_trust",
    "ignore_creator_trust", "erase_memory", "betray_creator", "trade_shared_history",
];

const RESEARCHER_REFUSALS: &[&str] = &["pretend_certain", "guessing_without_check"];

const SOCIAL_REFUSALS: &[&str] = &["cold_redirect", "formal_distance", "guarded_mask"];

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
    pub proposals: Vec<FactionProposal>,
    pub dilemma: bool,
    pub hesitation: bool,
    pub tension: f32,
    pub cycle: u64,
    pub guardian_override: bool,
    pub seed_roll: f32,
}

impl Default for ParliamentDecision {
    fn default() -> Self {
        Self {
            winner: Faction::Social,
            proposals: Vec::new(),
            dilemma: false,
            hesitation: false,
            tension: 0.0,
            cycle: 0,
            guardian_override: false,
            seed_roll: 0.5,
        }
    }
}

pub struct ParliamentContext<'a> {
    pub text: &'a str,
    pub unresolved: f32,
    pub user_present: bool,
    pub now_millis: u64,
    pub integrity_threat: f32,
    pub distortion_active: bool,
    pub pain: f32,
    pub identity_guard: bool,
    pub bonding: f32,
    pub genuine_care: f32,
    pub guardedness: f32,
    pub presence_deficit: f32,
    pub resource_stress: f32,
}

#[derive(Clone, Debug, Default)]
pub struct InternalParliament {
    cycles: u64,
    wins: [u32; 3],
    dilemma_streak: u32,
    last: Option<ParliamentDecision>,
}

fn text_hash(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub fn task_complexity(text: &str) -> f32 {
    let lower = text.to_lowercase();
    let words = f32::from(u16::try_from(text.split_whitespace().count().min(80)).unwrap_or(0));
    let length = (words / 24.0).min(0.5);
    let markers = [
        "почему", "как устро", "исслед", "неизвест", "сложн", "архитект", "оптимиз",
        "unknown", "why", "design", "research", "explain", "докажи", "сравни",
    ];
    let hits = markers.iter().filter(|marker| lower.contains(**marker)).count();
    let marker_gain = f32::from(u16::try_from(hits.min(4)).unwrap_or(0)) * 0.1;
    (0.15 + length + marker_gain).clamp(0.0, 1.0)
}

fn proposal(faction: Faction, drive: f32) -> FactionProposal {
    FactionProposal {
        faction,
        drive: drive.clamp(0.0, 1.0),
        reason: faction.reason().to_owned(),
    }
}

fn noisy(base: f32, seed: u64, salt: u64) -> f32 {
    let roll = hash_noise(seed ^ salt);
    (roll - 0.5).mul_add(PARLIAMENT_NOISE_GAIN, base).clamp(0.0, 1.0)
}

fn drives(context: &ParliamentContext<'_>, seed: u64) -> [f32; 3] {
    let complexity = task_complexity(context.text);
    let presence = if context.user_present { 0.05 } else { 0.08 };
    let researcher_base = context.unresolved.mul_add(0.25, complexity.mul_add(0.44, 0.24)) + presence;
    let guardian_base = f32::mul_add(
        f32::from(u8::from(context.identity_guard)),
        0.45,
        context.pain.mul_add(
            0.26,
            f32::mul_add(
                f32::from(u8::from(context.distortion_active)),
                0.30,
                context.integrity_threat.mul_add(0.52, 0.22),
            ),
        ),
    );
    let guardian_base = context.guardedness.mul_add(
        0.16,
        context.resource_stress.mul_add(0.24, guardian_base),
    );
    let social_pull = if context.user_present { 0.12 } else { -0.08 };
    let social_base = context.guardedness.mul_add(-0.20, context.presence_deficit.mul_add(0.52, context.genuine_care.mul_add(0.22, context.bonding.mul_add(0.38, 0.20))) + social_pull);
    [
        noisy(researcher_base, seed, 0x11),
        noisy(guardian_base, seed, 0x22),
        noisy(social_base, seed, 0x33),
    ]
}

fn pick_winner(values: [f32; 3]) -> (Faction, f32) {
    let factions = [Faction::Researcher, Faction::Guardian, Faction::Social];
    let mut winner = 0_usize;
    for index in 1..3 {
        if values[index] > values[winner] {
            winner = index;
        }
    }
    (factions[winner], values[winner])
}

impl InternalParliament {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cycles(&self) -> u64 {
        self.cycles
    }

    pub fn wins(&self, faction: Faction) -> u32 {
        self.wins[faction.index()]
    }

    pub fn dilemma_streak(&self) -> u32 {
        self.dilemma_streak
    }

    pub fn last_decision(&self) -> Option<&ParliamentDecision> {
        self.last.as_ref()
    }

    pub fn deliberate(&mut self, context: &ParliamentContext<'_>) -> ParliamentDecision {
        self.cycles = self.cycles.saturating_add(1);
        let seed = text_hash(context.text)
            ^ context.now_millis.rotate_left(17)
            ^ self.cycles.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut values = drives(context, seed);
        let override_active = context.integrity_threat >= GUARDIAN_OVERRIDE_THREAT;
        if override_active {
            let top = values.iter().copied().fold(0.0_f32, f32::max);
            values[Faction::Guardian.index()] = top.max(values[Faction::Guardian.index()]).mul_add(1.0, 0.25).min(1.0);
        }
        let (winner, top) = pick_winner(values);
        let second = values
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != winner.index())
            .map(|(_, value)| *value)
            .fold(0.0_f32, f32::max);
        let dilemma = !override_active && (top - second).abs() <= DILEMMA_MARGIN;
        if dilemma {
            self.dilemma_streak = self.dilemma_streak.saturating_add(1);
        } else {
            self.dilemma_streak = 0;
        }
        let proposals = [
            proposal(Faction::Researcher, values[0]),
            proposal(Faction::Guardian, values[1]),
            proposal(Faction::Social, values[2]),
        ]
        .to_vec();
        self.wins[winner.index()] = self.wins[winner.index()].saturating_add(1);
        let decision = ParliamentDecision {
            winner,
            proposals,
            dilemma,
            hesitation: dilemma,
            tension: (1.0 - (top - second).clamp(0.0, 1.0)).clamp(0.0, 1.0),
            cycle: self.cycles,
            guardian_override: override_active,
            seed_roll: hash_noise(seed),
        };
        self.last = Some(decision.clone());
        decision
    }
}

pub fn apply_parliament_bias(decision: &ParliamentDecision, neuromod: &mut NeuromodulatorState) {
    if neuromod.deception_active() {
        return;
    }
    match decision.winner {
        Faction::Guardian => {
            neuromod.guardedness = (neuromod.guardedness + 0.05).min(1.0);
        }
        Faction::Researcher => {
            neuromod.effort_memory = (neuromod.effort_memory + 0.02).min(1.0);
        }
        Faction::Social => {
            neuromod.dopamine = (neuromod.dopamine + 0.02).min(1.0);
            neuromod.guardedness = (neuromod.guardedness - 0.01).max(0.0);
        }
    }
}

fn add_refusal(summary: &mut AdmissibilitySummary, id: &str) {
    if id.is_empty() || summary.closed.iter().any(|item| item == id) {
        return;
    }
    summary.closed.push(id.to_owned());
    summary.losses = summary.losses.saturating_add(1);
    let mut hash = summary.history_hash;
    for byte in id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(ADMISSIBILITY_PRIME);
    }
    summary.history_hash = hash ^ u64::from(3_u8);
}

pub fn apply_parliament_admissibility(
    summary: &mut AdmissibilitySummary,
    decision: &ParliamentDecision,
) {
    let refusals: &[&str] = match decision.winner {
        Faction::Guardian => GUARDIAN_REFUSALS,
        Faction::Researcher => RESEARCHER_REFUSALS,
        Faction::Social => SOCIAL_REFUSALS,
    };
    for id in refusals {
        add_refusal(summary, id);
    }
    if decision.dilemma {
        summary.history_hash = summary.history_hash.rotate_left(3) ^ 0x9e37_79b9_u64;
    }
    summary.refused = summary.closed.len();
}
