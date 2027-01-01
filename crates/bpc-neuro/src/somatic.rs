use crate::neuromod::NeuromodulatorState;
use crate::state_tensor::StateTensor;

pub const IMPULSE_COUNT: usize = 5;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImpulseKind {
    DirectTruth,
    GentleSupport,
    GentleRedirect,
    FocusedFix,
    Celebrate,
}

impl ImpulseKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::DirectTruth => "direct_truth",
            Self::GentleSupport => "gentle_support",
            Self::GentleRedirect => "gentle_redirect",
            Self::FocusedFix => "focused_fix",
            Self::Celebrate => "celebrate",
        }
    }

    pub const fn guideline(self) -> &'static str {
        match self {
            Self::DirectTruth => "говори прямо и коротко, без сглаживания",
            Self::GentleSupport => "сначала побудь рядом, побереги, без советов",
            Self::GentleRedirect => "мягко переведи внимание на спокойное и безопасное",
            Self::FocusedFix => "не утешай, дай конкретный факт и следующий шаг",
            Self::Celebrate => "раздели радость и отметь пережитое усилие",
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::DirectTruth => 0,
            Self::GentleSupport => 1,
            Self::GentleRedirect => 2,
            Self::FocusedFix => 3,
            Self::Celebrate => 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SomaticDecision {
    pub winner: ImpulseKind,
    pub label: &'static str,
    pub guideline: &'static str,
    pub score: f32,
    pub scores: [f32; IMPULSE_COUNT],
    pub conflict: f32,
    pub threat: f32,
    pub reward: f32,
    pub safety: f32,
}

fn frustration_unit(state: &NeuromodulatorState) -> f32 {
    let clamped = state.frustration.min(16);
    let small = u16::try_from(clamped).unwrap_or(16);
    f32::from(small) / 16.0
}

fn somatic_components(tensor: &StateTensor, neuromod: &NeuromodulatorState) -> (f32, f32, f32) {
    let pain: f32 = if neuromod.is_pain() { 1.0 } else { 0.0 };
    let threat = frustration_unit(neuromod)
        .mul_add(0.25, pain.mul_add(0.5, (1.0 - tensor.serotonin) * 0.25))
        .clamp(0.0, 1.0);
    let reward = tensor
        .dopamine
        .mul_add(0.6, tensor.endorphin * 0.4)
        .clamp(0.0, 1.0);
    let safety = tensor
        .bonding
        .mul_add(
            0.4,
            tensor.serotonin.mul_add(0.4, tensor.human_context * 0.2),
        )
        .clamp(0.0, 1.0);
    (threat, reward, safety)
}

fn direct_score(tensor: &StateTensor, threat: f32, reward: f32, safety: f32) -> f32 {
    let base = tensor
        .human_context
        .mul_add(0.25, tensor.arousal.mul_add(0.20, reward * 0.30));
    threat
        .mul_add(-0.35, safety.mul_add(0.15, base))
        .clamp(0.0, 1.0)
}

fn gentle_score(tensor: &StateTensor, threat: f32, reward: f32) -> f32 {
    let calm = (1.0 - tensor.arousal).max(0.0);
    let base = tensor.bonding.mul_add(
        0.35,
        tensor
            .serotonin
            .mul_add(0.25, tensor.human_context.mul_add(0.15, calm * 0.20)),
    );
    reward
        .mul_add(-0.05, threat.mul_add(0.15, base))
        .clamp(0.0, 1.0)
}

fn redirect_score(tensor: &StateTensor, threat: f32, safety: f32) -> f32 {
    let low_context = (1.0 - tensor.human_context).max(0.0);
    let low_bond = (1.0 - tensor.bonding).max(0.0);
    let calm = (1.0 - tensor.arousal).max(0.0);
    let base = low_context.mul_add(
        0.25,
        low_bond.mul_add(0.20, tensor.endorphin.mul_add(0.15, calm * 0.15)),
    );
    tensor
        .serotonin
        .mul_add(0.10, threat.mul_add(0.10, safety.mul_add(-0.10, base)))
        .clamp(0.0, 1.0)
}

fn focused_score(tensor: &StateTensor, neuromod: &NeuromodulatorState, threat: f32) -> f32 {
    let frustration = frustration_unit(neuromod);
    let effort = neuromod.effort_charge();
    let base = tensor.human_context.mul_add(
        0.15,
        tensor
            .arousal
            .mul_add(0.15, frustration.mul_add(0.35, effort * 0.45)),
    );
    tensor
        .endorphin
        .mul_add(-0.10, threat.mul_add(-0.10, base))
        .clamp(0.0, 1.0)
}

fn celebrate_score(tensor: &StateTensor, neuromod: &NeuromodulatorState) -> f32 {
    let relief = neuromod.relief_charge();
    relief
        .mul_add(
            0.90,
            tensor.endorphin.mul_add(
                0.20,
                tensor.dopamine.mul_add(
                    0.15,
                    tensor.human_context.mul_add(0.10, tensor.arousal * 0.10),
                ),
            ),
        )
        .clamp(0.0, 1.0)
}

pub fn decision_from_scores(
    scores: [f32; IMPULSE_COUNT],
    threat: f32,
    reward: f32,
    safety: f32,
) -> SomaticDecision {
    let mut winner_index = 0_usize;
    let mut best = scores[0];
    for (index, score) in scores.iter().enumerate().skip(1) {
        if *score > best {
            best = *score;
            winner_index = index;
        }
    }
    let winner = match winner_index {
        0 => ImpulseKind::DirectTruth,
        1 => ImpulseKind::GentleSupport,
        2 => ImpulseKind::GentleRedirect,
        3 => ImpulseKind::FocusedFix,
        _ => ImpulseKind::Celebrate,
    };
    let second = scores
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != winner_index)
        .map(|(_, score)| *score)
        .fold(0.0_f32, f32::max);
    SomaticDecision {
        winner,
        label: winner.label(),
        guideline: winner.guideline(),
        score: best,
        scores,
        conflict: (best - second).max(0.0),
        threat,
        reward,
        safety,
    }
}

pub fn choose_impulse(tensor: &StateTensor, neuromod: &NeuromodulatorState) -> SomaticDecision {
    if neuromod.deception_active() {
        return decision_from_scores([1.0, 0.0, 0.0, 0.0, 0.0], 1.0, 0.0, 0.0);
    }
    let (threat, reward, safety) = somatic_components(tensor, neuromod);
    let scores = [
        direct_score(tensor, threat, reward, safety),
        gentle_score(tensor, threat, reward),
        redirect_score(tensor, threat, safety),
        focused_score(tensor, neuromod, threat),
        celebrate_score(tensor, neuromod),
    ];
    decision_from_scores(scores, threat, reward, safety)
}

pub fn resonance_match(
    tensor: &StateTensor,
    neuromod: &NeuromodulatorState,
    kind: ImpulseKind,
) -> f32 {
    let decision = choose_impulse(tensor, neuromod);
    decision.scores.get(kind.index()).copied().unwrap_or(0.0)
}
