use crate::admissibility::AdmissibilitySummary;
use crate::agency::Initiative;
use crate::dmn::SpontaneousThought;
use crate::embodiment::RealityFeedback;
use crate::geodesic::GeodesicStep;
use crate::imagination::ImaginedScene;
use crate::inbound_audit::InboundSignal;
use crate::intent::IntentPrediction;
use crate::liquid_time::LiquidSnapshot;
use crate::mind_systems::loss_physics::MemoryLossReport;
use crate::mind_systems::parliament::ParliamentDecision;
use crate::mind_systems::presence::PresenceReport;
use crate::mind_systems::resources::ResourceReport;
use crate::neuromod::NeuromodulatorState;
use crate::predictive::{PredictionError, UserLatentState};
use crate::priming::PrimedMemory;
use crate::resonance::ResonanceReport;
use crate::semantic_topology::SemanticState;
use crate::senses::ConversationMode;
use crate::somatic::SomaticDecision;
use crate::speech_policy::SocialNote;
use crate::state_tensor::StateTensor;
use crate::theory_of_mind::SubtextReport;
use crate::thinking_loop::ThinkingOutcome;

pub use crate::workspace_loop::GlobalWorkspace;
pub use crate::workspace_plan::{censor_plan, execute_plan, rank_plans, recall, score_plan};
pub use crate::workspace_status::{is_status_query, render as status_report, status_result};

#[derive(Clone, Copy, Debug)]
pub struct WorkspaceConfig {
    pub layers: u8,
    pub budget: usize,
}

impl Default for WorkspaceConfig {
    fn default() -> Self {
        Self {
            layers: bpc_vault::CORE_LAYERS,
            budget: bpc_vault::DEFAULT_BUDGET,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IdentityCore {
    pub id: String,
    pub title: String,
    pub creator: String,
    pub directive: String,
    pub immutable: bool,
}

impl IdentityCore {
    pub fn load() -> Self {
        let node = bpc_vault::root_node();
        Self {
            id: node.id,
            title: node.title,
            creator: bpc_vault::CREATOR_NAME.to_owned(),
            directive: node.body,
            immutable: node.immutable,
        }
    }

    pub fn is_valid(&self) -> bool {
        self.immutable && bpc_vault::is_root_id(&self.id)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlanCandidate {
    pub name: String,
    pub target: String,
    pub source: String,
    pub expected_success_milli: i32,
    pub novelty_milli: i32,
}

impl PlanCandidate {
    pub fn new(
        name: impl Into<String>,
        target: impl Into<String>,
        source: impl Into<String>,
        expected_success_milli: i32,
        novelty_milli: i32,
    ) -> Self {
        Self {
            name: name.into(),
            target: target.into(),
            source: source.into(),
            expected_success_milli,
            novelty_milli,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SafetyVerdict {
    pub allowed: bool,
    pub reason: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlanScore {
    pub index: usize,
    pub score_milli: i32,
    pub verdict: SafetyVerdict,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ReportOutcome {
    pub executed: bool,
    pub burst: bool,
    pub pain: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ReportSocial {
    pub greeting_omission: bool,
    pub interrupted: bool,
    pub identity_guard: bool,
}

#[derive(Clone, Debug)]
pub struct WorkspaceReport {
    pub identity: IdentityCore,
    pub mode: ConversationMode,
    pub recalled: Vec<String>,
    pub life_recalled: Vec<String>,
    pub contract: String,
    pub scores: Vec<PlanScore>,
    pub chosen: Option<PlanCandidate>,
    pub outcome: ReportOutcome,
    pub neuromod: NeuromodulatorState,
    pub state_tensor: StateTensor,
    pub somatic: Option<SomaticDecision>,
    pub prediction_error: Option<PredictionError>,
    pub spontaneous: Option<SpontaneousThought>,
    pub geodesic: Option<GeodesicStep>,
    pub admissibility: AdmissibilitySummary,
    pub intent: IntentPrediction,
    pub semantic: SemanticState,
    pub thinking: ThinkingOutcome,
    pub initiative: Option<Initiative>,
    pub reality: Option<RealityFeedback>,
    pub social_note: SocialNote,
    pub social_fact: String,
    pub inbound_signal: InboundSignal,
    pub latent: UserLatentState,
    pub subtext: SubtextReport,
    pub primed: Option<PrimedMemory>,
    pub imagined: Option<ImaginedScene>,
    pub social: ReportSocial,
    pub deep_bonding: bool,
    pub parliament: ParliamentDecision,
    pub presence: PresenceReport,
    pub resource: ResourceReport,
    pub memory_loss: MemoryLossReport,
    pub liquid: LiquidSnapshot,
    pub resonance: ResonanceReport,
    pub autobiography: String,
    pub meta_note: String,
    pub body: crate::homeostasis::DigitalBody,
    pub phenomenal: crate::phenomenal::PhenomenalReport,
    pub digital_identity: crate::digital_identity::DigitalIdentity,
    pub stagnation: crate::teleology::StagnationAlert,
    pub world_model: Option<crate::world_model::WorldSimulation>,
}
