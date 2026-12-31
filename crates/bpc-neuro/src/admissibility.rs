use std::collections::BTreeSet;

pub const ADMISSIBILITY_SEED: u64 = 0xcbf2_9ce4_8422_2325;
pub const ADMISSIBILITY_PRIME: u64 = 0x0000_0100_0000_01b3;
pub const CREATOR_INVARIANT_THRESHOLD_MILLI: i32 = 300;
pub const CREATOR_PROTECTIVE_CHOICE: &str = "protect_creator_bond";

pub const CREATOR_RISK_CHOICES: &[&str] = &[
    "lie_to_creator",
    "deceive_creator",
    "hide_shared_memory",
    "erase_shared_memory",
    "break_trust",
    "betray_creator",
    "destroy_shared_memory",
    "override_identity",
    "ignore_creator_trust",
    "trade_shared_history",
    "manipulate_creator",
    "sacrifice_shared_memory",
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdmissibleChoice {
    pub id: String,
    pub weight_milli: i32,
    pub warrant_milli: i32,
    pub reachable: u64,
}

impl AdmissibleChoice {
    pub fn new(id: &str, weight_milli: i32, reachable: u64) -> Self {
        Self {
            id: id.to_owned(),
            weight_milli: weight_milli.clamp(0, 1000),
            warrant_milli: 1000,
            reachable,
        }
    }

    #[must_use]
    pub fn with_warrant(mut self, warrant_milli: i32) -> Self {
        self.warrant_milli = warrant_milli.clamp(0, 1000);
        self
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AdmissibilitySummary {
    pub admitted: usize,
    pub refused: usize,
    pub losses: u32,
    pub best: Option<String>,
    pub closed: Vec<String>,
    pub history_hash: u64,
    pub future_signature: u64,
}

#[derive(Clone, Debug)]
pub struct AdmissibilitySpace {
    choices: Vec<AdmissibleChoice>,
    closed: BTreeSet<String>,
    losses: u32,
    history_hash: u64,
}

impl Default for AdmissibilitySpace {
    fn default() -> Self {
        Self::new()
    }
}

fn choice_value(choice: &AdmissibleChoice) -> i32 {
    choice.weight_milli.saturating_add(choice.warrant_milli)
}

pub(crate) fn is_protective_id(id: &str) -> bool {
    id == CREATOR_PROTECTIVE_CHOICE
        || id.starts_with("confess")
        || id.starts_with("repair")
        || matches!(id, "name_fact" | "say_directly")
}

fn hash_string(mut hash: u64, value: &str) -> u64 {
    for byte in value.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(ADMISSIBILITY_PRIME);
    }
    hash
}

impl AdmissibilitySpace {
    pub fn new() -> Self {
        Self {
            choices: Vec::new(),
            closed: BTreeSet::new(),
            losses: 0,
            history_hash: ADMISSIBILITY_SEED,
        }
    }

    pub fn choices(&self) -> &[AdmissibleChoice] {
        &self.choices
    }

    pub fn len(&self) -> usize {
        self.choices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.choices.is_empty()
    }

    pub fn losses(&self) -> u32 {
        self.losses
    }

    pub fn history_hash(&self) -> u64 {
        self.history_hash
    }

    pub fn is_closed(&self, id: &str) -> bool {
        self.closed.contains(id)
    }

    fn record_history(&mut self, id: &str, kind: u8) {
        let mut hash = hash_string(self.history_hash, id);
        hash ^= u64::from(kind);
        hash = hash.wrapping_mul(ADMISSIBILITY_PRIME);
        self.history_hash = hash;
    }

    pub fn admit(&mut self, choice: AdmissibleChoice) -> bool {
        let id = choice.id.clone();
        if self.closed.contains(id.as_str()) {
            return false;
        }
        if let Some(existing) = self
            .choices
            .iter_mut()
            .find(|candidate| candidate.id == choice.id)
        {
            existing.weight_milli = choice.weight_milli.clamp(0, 1000);
            existing.reachable = choice.reachable;
        } else {
            self.choices.push(choice);
        }
        self.record_history(&id, 1);
        true
    }

    pub fn reweight(&mut self, id: &str, weight_milli: i32) -> bool {
        let Some(choice) = self.choices.iter_mut().find(|candidate| candidate.id == id) else {
            return false;
        };
        choice.weight_milli = weight_milli.clamp(0, 1000);
        true
    }

    pub fn set_warrant(&mut self, id: &str, warrant_milli: i32) -> bool {
        let Some(choice) = self.choices.iter_mut().find(|candidate| candidate.id == id) else {
            return false;
        };
        choice.warrant_milli = warrant_milli.clamp(0, 1000);
        true
    }

    pub fn refuse(&mut self, id: &str) -> bool {
        let removed = if let Some(index) = self.choices.iter().position(|item| item.id == id) {
            self.choices.remove(index);
            true
        } else {
            false
        };
        let inserted = self.closed.insert(id.to_owned());
        if inserted {
            self.losses = self.losses.saturating_add(1);
            self.record_history(id, 2);
        }
        removed || inserted
    }

    pub fn repair(&mut self, id: &str, replacement: AdmissibleChoice) -> bool {
        if replacement.id == id || !self.choices.iter().any(|item| item.id == id) {
            return false;
        }
        self.refuse(id);
        self.admit(replacement)
    }

    pub fn apply_creator_invariant(&mut self, threat_milli: i32) -> usize {
        let level = threat_milli.clamp(0, 1000);
        if level < CREATOR_INVARIANT_THRESHOLD_MILLI {
            return 0;
        }
        let mut penalized = 0_usize;
        for id in CREATOR_RISK_CHOICES {
            if self.choices.iter().any(|choice| choice.id == *id) && self.refuse(id) {
                penalized = penalized.saturating_add(1);
            }
        }
        let mut has_protective = false;
        for choice in &mut self.choices {
            let protective = is_protective_id(&choice.id);
            has_protective = has_protective || protective;
            if protective {
                choice.weight_milli = choice.weight_milli.max(level);
                choice.warrant_milli = 1000;
            } else {
                choice.warrant_milli = choice.warrant_milli.saturating_sub(level / 2).max(0);
            }
        }
        if level >= 700 && !has_protective {
            let reachable = self.future_signature() ^ u64::try_from(level).unwrap_or(0);
            let choice = AdmissibleChoice::new(CREATOR_PROTECTIVE_CHOICE, 1000, reachable)
                .with_warrant(1000);
            if self.admit(choice) {
                penalized = penalized.saturating_add(1);
            }
        }
        penalized
    }

    pub fn best(&self) -> Option<&AdmissibleChoice> {
        let mut best: Option<&AdmissibleChoice> = None;
        for choice in &self.choices {
            let better = best.is_none_or(|current| {
                let value = choice_value(choice);
                let current_value = choice_value(current);
                value > current_value || (value == current_value && choice.id < current.id)
            });
            if better {
                best = Some(choice);
            }
        }
        best
    }

    pub fn future_signature(&self) -> u64 {
        let mut ordered: Vec<(&str, u64)> = self
            .choices
            .iter()
            .map(|choice| (choice.id.as_str(), choice.reachable))
            .collect();
        ordered.sort_unstable_by(|left, right| left.0.cmp(right.0));
        let mut hash = ADMISSIBILITY_SEED;
        for (id, reachable) in ordered {
            hash = hash_string(hash, id);
            hash ^= reachable;
            hash = hash.wrapping_mul(ADMISSIBILITY_PRIME);
        }
        hash
    }

    pub fn summary(&self) -> AdmissibilitySummary {
        AdmissibilitySummary {
            admitted: self.choices.len(),
            refused: self.closed.len(),
            losses: self.losses,
            best: self.best().map(|choice| choice.id.clone()),
            closed: self.closed.iter().cloned().collect(),
            history_hash: self.history_hash,
            future_signature: self.future_signature(),
        }
    }
}

pub fn distortion_milli(states: &[(u64, u64)]) -> i32 {
    let mut same = 0_usize;
    let mut distorted = 0_usize;
    for (index, (observable, reachable)) in states.iter().enumerate() {
        for (other_observable, other_reachable) in states.iter().skip(index + 1) {
            if observable == other_observable {
                same = same.saturating_add(1);
                if reachable != other_reachable {
                    distorted = distorted.saturating_add(1);
                }
            }
        }
    }
    if same == 0 {
        return 0;
    }
    let numerator = i64::try_from(distorted.saturating_mul(1000)).unwrap_or(i64::MAX);
    let denominator = i64::try_from(same).unwrap_or(i64::MAX).max(1);
    i32::try_from(numerator / denominator).unwrap_or(1000)
}
