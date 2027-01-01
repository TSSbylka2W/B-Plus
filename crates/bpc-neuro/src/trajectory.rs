use crate::geodesic::{GeodesicPoint, ThoughtPhase};
use crate::mind_systems::presence::PresenceState;
use crate::neuromod::NeuromodulatorState;
use crate::semantic_topology::SemanticState;
use crate::social_note::SocialNote;
use crate::state_tensor::THOUGHT_DIM;
use crate::trajectory_codec::{decode, encode};
use crate::trajectory_distortion::{load_distortion_state, save_distortion_state};
use crate::workspace::GlobalWorkspace;
use bpc_vault::{LifeEpisode, Node, append_episode, timeline};
use std::path::Path;

pub const SNAPSHOT_CONTEXT: &str = "anastasia_state";
pub const SNAPSHOT_TAG: &str = "anastasia_state";
pub const GREETING_OMISSION_TAG: &str = "contact_omission";

#[derive(Clone, Debug, PartialEq)]
pub struct TrajectorySnapshot {
    pub neuromod: NeuromodulatorState,
    pub thought: [f32; THOUGHT_DIM],
    pub semantic: SemanticState,
    pub geodesic_point: Option<GeodesicPoint>,
    pub geodesic_isomer: Option<u64>,
    pub greeting_omission: bool,
    pub last_social_note: SocialNote,
    pub identity_guard: bool,
    pub deep_bond_committed: bool,
    pub pending_thought: String,
    pub pending_millis: u64,
    pub last_unresolved: f32,
    pub last_phase: ThoughtPhase,
    pub recent_signatures: Vec<u64>,
    pub presence: PresenceState,
}

pub fn capture(workspace: &GlobalWorkspace) -> TrajectorySnapshot {
    let (geodesic_point, geodesic_isomer) = workspace.runtime_geodesic_tail();
    TrajectorySnapshot {
        neuromod: workspace.neuromod,
        thought: workspace.thought,
        semantic: workspace.runtime_semantic(),
        geodesic_point,
        geodesic_isomer,
        greeting_omission: workspace.greeting_omission,
        last_social_note: workspace.last_social_note,
        identity_guard: workspace.identity_guard,
        deep_bond_committed: workspace.deep_bond_committed,
        pending_thought: workspace.pending_thought.clone(),
        pending_millis: workspace.pending_millis,
        last_unresolved: workspace.last_unresolved,
        last_phase: workspace.last_phase,
        recent_signatures: workspace.recent_signatures.clone(),
        presence: workspace.presence.clone(),
    }
}

pub fn restore(workspace: &mut GlobalWorkspace, snapshot: &TrajectorySnapshot) {
    workspace.neuromod = snapshot.neuromod;
    workspace.greeting_omission = snapshot.greeting_omission;
    workspace.last_social_note = snapshot.last_social_note;
    workspace.identity_guard = snapshot.identity_guard;
    workspace.deep_bond_committed = snapshot.deep_bond_committed;
    workspace.pending_thought.clone_from(&snapshot.pending_thought);
    workspace.pending_millis = snapshot.pending_millis;
    workspace.last_unresolved = snapshot.last_unresolved;
    workspace.last_phase = snapshot.last_phase;
    workspace.recent_signatures.clone_from(&snapshot.recent_signatures);
    workspace.presence = snapshot.presence.clone();
    workspace.thought = snapshot.thought;
    workspace.last_tensor.arousal = snapshot.neuromod.arousal;
    workspace.last_tensor.bonding = snapshot.neuromod.bonding;
    workspace.last_tensor.dopamine = snapshot.neuromod.dopamine;
    workspace.last_tensor.serotonin = snapshot.neuromod.serotonin;
    workspace.last_tensor.endorphin = snapshot.neuromod.endorphin;
    workspace.last_tensor.thought = snapshot.thought;
    workspace.restore_runtime_semantic(snapshot.semantic.clone());
    workspace.restore_runtime_geodesic(
        snapshot.thought,
        snapshot.geodesic_point,
        snapshot.geodesic_isomer,
    );
}

fn episode_valence(neuromod: &NeuromodulatorState) -> f32 {
    (neuromod.dopamine - 0.5)
        .mul_add(2.0, neuromod.serotonin - 0.6)
        .clamp(-1.0, 1.0)
}

pub fn save_snapshot(root: &Path, snapshot: &TrajectorySnapshot) -> Result<Node, String> {
    save_distortion_state(root, &snapshot.semantic)?;
    let now = bpc_vault::unix_now().saturating_mul(1000);
    let energy = snapshot.neuromod.arousal.max(snapshot.neuromod.norepinephrine);
    let mut episode = LifeEpisode::new(
        now,
        episode_valence(&snapshot.neuromod),
        energy,
        SNAPSHOT_CONTEXT,
        encode(snapshot),
    );
    episode.tags.push(SNAPSHOT_TAG.to_owned());
    if snapshot.greeting_omission {
        episode.tags.push(GREETING_OMISSION_TAG.to_owned());
    }
    append_episode(root, &episode)
}

fn snapshot_payload(node: &Node) -> Option<&str> {
    node.body.split("story=").nth(1).map(str::trim)
}

fn snapshot_time(node: &Node) -> u64 {
    node.body
        .split_whitespace()
        .find_map(|part| {
            part.strip_prefix("time=")
                .and_then(|value| value.parse::<u64>().ok())
        })
        .unwrap_or_else(|| node.stamp.saturating_mul(1000))
}

fn load_snapshot_with_time(root: &Path) -> Option<(TrajectorySnapshot, u64)> {
    for node in timeline(root, 64) {
        if !node.tags.iter().any(|tag| tag == SNAPSHOT_TAG) {
            continue;
        }
        let Some(payload) = snapshot_payload(&node) else {
            continue;
        };
        if let Some(mut snapshot) = decode(payload) {
            snapshot.greeting_omission = node
                .tags
                .iter()
                .any(|tag| tag == GREETING_OMISSION_TAG);
            if snapshot.semantic.distortion_milli > 0 {
                snapshot.semantic.distortion = load_distortion_state(
                    root,
                    snapshot.semantic.distortion_milli,
                );
            }
            return Some((snapshot, snapshot_time(&node)));
        }
    }
    None
}

pub fn load_workspace(root: &Path) -> GlobalWorkspace {
    let mut workspace = GlobalWorkspace::new();
    if let Some((snapshot, timestamp)) = load_snapshot_with_time(root) {
        restore(&mut workspace, &snapshot);
        workspace.last_contact_millis = timestamp;
    }
    workspace
}

pub fn save_workspace(root: &Path, workspace: &GlobalWorkspace) -> Result<Node, String> {
    save_snapshot(root, &capture(workspace))
}

pub fn is_state_snapshot(node: &Node) -> bool {
    node.tags.iter().any(|tag| tag == SNAPSHOT_TAG)
        || node.body.contains("context=anastasia_state")
}

pub const SESSION_FILE: &str = "neuro_session.snap";

fn session_path(root: &Path) -> std::path::PathBuf {
    root.join(".bpc").join(SESSION_FILE)
}

pub fn save_workspace_session(root: &Path, workspace: &GlobalWorkspace) -> Result<(), String> {
    let snapshot = capture(workspace);
    save_distortion_state(root, &snapshot.semantic)?;
    let path = session_path(root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&path, encode(&snapshot).as_bytes()).map_err(|error| error.to_string())
}

pub fn load_workspace_session(root: &Path) -> Option<GlobalWorkspace> {
    let payload = std::fs::read_to_string(session_path(root)).ok()?;
    let mut snapshot = decode(payload.trim())?;
    if snapshot.semantic.distortion_milli > 0 {
        snapshot.semantic.distortion =
            load_distortion_state(root, snapshot.semantic.distortion_milli);
    }
    let mut workspace = GlobalWorkspace::new();
    restore(&mut workspace, &snapshot);
    workspace.last_contact_millis = workspace.presence.snapshot().last_contact_millis;
    Some(workspace)
}
