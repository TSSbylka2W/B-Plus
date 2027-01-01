use crate::ask_bridge::{PreparedAsk, audit_with_workspace, prepare_with_workspace};
use crate::senses::unix_millis;
use crate::trajectory::{
    load_workspace, load_workspace_session, save_workspace_session,
};
use crate::truth_audit::{AnswerProvenance, DeceptionConflict};
use crate::workspace::WorkspaceReport;
use crate::workspace_loop::GlobalWorkspace;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::Path;

const HISTORY_TURNS: usize = 4;
const HISTORY_CHARS: usize = 180;

pub struct AskSession {
    workspace: GlobalWorkspace,
    history: VecDeque<(String, String)>,
    last_active_millis: u64,
}

fn shorten(text: &str) -> String {
    let clipped: String = text.chars().take(HISTORY_CHARS).collect();
    clipped.replace('\n', " ")
}

impl AskSession {
    pub fn load(root: &Path) -> Self {
        let workspace = load_workspace_session(root).unwrap_or_else(|| load_workspace(root));
        Self {
            workspace,
            history: VecDeque::new(),
            last_active_millis: 0,
        }
    }

    pub fn presence_deficit(&self) -> f32 {
        self.workspace.presence_deficit()
    }

    pub fn last_active_millis(&self) -> u64 {
        self.last_active_millis
    }

    pub fn idle_tick(&mut self, now_millis: u64) {
        if now_millis > 0 {
            self.workspace.idle_presence(now_millis);
        }
    }

    fn recent_context(&self) -> String {
        let mut out = String::new();
        for (user, assistant) in &self.history {
            let _ = writeln!(
                out,
                "dialogue: user={} assistant={}",
                shorten(user),
                shorten(assistant)
            );
        }
        out
    }

    pub fn prepare(&mut self, root: &Path, query: &str) -> PreparedAsk {
        self.last_active_millis = unix_millis();
        let context = self.recent_context();
        prepare_with_workspace(&mut self.workspace, root, query, &context)
    }

    pub fn record_and_audit(
        &mut self,
        root: &Path,
        query: &str,
        report: &WorkspaceReport,
        answer: &str,
        provenance: AnswerProvenance,
    ) -> Option<DeceptionConflict> {
        let conflict =
            audit_with_workspace(&mut self.workspace, query, report, answer, provenance);
        self.history.push_back((query.to_owned(), answer.to_owned()));
        while self.history.len() > HISTORY_TURNS {
            self.history.pop_front();
        }
        let _ = save_workspace_session(root, &self.workspace);
        conflict
    }
}
