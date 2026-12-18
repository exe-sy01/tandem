use crate::model::{Agent, Target};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Outgoing {
    pub text: String,
    pub files: Vec<String>,
    pub target: Target,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Prompt {
    pub id: String,
    pub outgoing: Outgoing,
    #[serde(default)]
    pub resumed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<crate::engine::FlowRun>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<crate::model::Flow>,
}

impl Prompt {
    pub fn new(outgoing: Outgoing) -> Self {
        Self { id: uuid::Uuid::new_v4().to_string(), outgoing, resumed: false, flow: None, mode: None }
    }

    fn status(&self, state: &str) -> Value {
        let mut status = json!({
            "id": self.id,
            "title": crate::util::one_line(&self.outgoing.text, 120),
            "agents": self.outgoing.target.agents().iter().map(|a| a.name()).collect::<Vec<_>>(),
            "state": state,
        });
        if let Some(flow) = &self.flow {
            status["workflow"] = json!(flow.kind.label());
            status["workflow_step"] = json!(flow.step + 1);
            status["next_agent"] = json!(flow.expect.name());
            if let Some(review) = flow.review_status() {
                status["review"] = review;
            }
        }
        status
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Queued,
    Running,
    Completed,
    Failed,
    Interrupted,
    Cancelled,
}

impl TaskState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Queued => "Queued",
            Self::Running => "Running",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
            Self::Interrupted => "Interrupted",
            Self::Cancelled => "Cancelled",
        }
    }

    pub fn settled(self) -> bool {
        !matches!(self, Self::Queued | Self::Running)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PeerTask {
    pub id: String,
    pub title: String,
    pub message: String,
    pub from: Agent,
    pub to: Agent,
    pub state: TaskState,
    #[serde(default)]
    pub resumed: bool,
    pub result: String,
    pub updated: i64,
    /// Tasks that must be completed first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<String>,
    /// The approved plan this task is a step of, by artifact ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
}

impl PeerTask {
    pub fn status(&self, result: bool) -> Value {
        let mut status = json!({
            "id": self.id,
            "title": self.title,
            "requested_by": self.from.name(),
            "owner": self.to.name(),
            "state": self.state,
            "updated_at": self.updated,
        });
        if !self.after.is_empty() {
            status["depends_on"] = json!(self.after);
        }
        if let Some(board) = &self.board {
            status["plan_artifact"] = json!(board);
        }
        if result {
            status["message"] = json!(self.message);
            status["result"] = json!(self.result);
        }
        status
    }

    pub fn response(&self, timed_out: bool) -> Value {
        let mut status = self.status(true);
        status["timed_out"] = json!(timed_out);
        let result = if self.result.is_empty() { String::new() } else { format!("\n{}", self.result) };
        let wait = if timed_out { "Wait timed out. " } else { "" };
        json!({
            "text": format!("{wait}{} · {} · {} ({}){result}", self.state.label(), self.title, self.to.name(), self.id),
            "structured": status,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionProposal {
    pub id: String,
    pub agent: Agent,
    pub title: String,
    pub task: String,
    pub project: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkState {
    pub parent_session: Option<String>,
    pub session_proposals: Vec<SessionProposal>,
    pub office: OfficeData,
    pub queue: VecDeque<Prompt>,
    pub active: Vec<Prompt>,
    pub interrupted: Vec<Prompt>,
    pub tasks: Vec<PeerTask>,
    pub artifacts: Vec<crate::project::Artifact>,
    pub checks: Vec<crate::project::CheckRun>,
}

impl WorkState {
    pub fn recover(&mut self) -> bool {
        let mut changed = !self.active.is_empty();
        self.interrupted.append(&mut self.active);
        for task in self.tasks.iter_mut().filter(|t| t.state == TaskState::Running) {
            task.state = TaskState::Interrupted;
            task.updated = crate::util::now();
            changed = true;
        }
        for check in self.checks.iter_mut().filter(|check| check.result.is_none()) {
            check.result = Some(crate::project::CheckResult::blocked("Interrupted when Tandem closed"));
            changed = true;
        }
        changed
    }

    pub fn status(&self) -> Value {
        let prompts = self.active.iter().map(|p| p.status("running"))
            .chain(self.interrupted.iter().map(|p| p.status("interrupted")))
            .chain(self.queue.iter().map(|p| p.status("queued"))).collect::<Vec<_>>();
        let tasks = self.tasks.iter().rev().take(50).map(|t| t.status(false)).collect::<Vec<_>>();
        json!({ "prompts": prompts, "tasks": tasks })
    }
}

/// Local, per-conversation state. Excluded from provider-facing work.status().
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OfficeData {
    pub coins: u32,
    pub avatar: u8,
    pub looks: Vec<u8>,
    pub rooms: u8,
    pub items: Vec<Furnishing>,
    pub cards: Vec<String>,
}

impl Default for OfficeData {
    fn default() -> Self {
        Self { coins: 100, avatar: 0, looks: vec![], rooms: 0, items: vec![], cards: vec![] }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Furnishing {
    pub kind: u8,
    pub room: u8,
    pub x: u8,
    pub y: u8,
    pub rotation: u8,
}

impl OfficeData {
    pub fn place(&mut self, item: Furnishing, moving: Option<usize>) -> Result<(), &'static str> {
        if item.room > self.rooms.saturating_add(1) || !(1..15).contains(&item.x) || !(2..11).contains(&item.y) {
            return Err("Choose a free tile inside a room.");
        }
        if self.items.iter().enumerate().any(|(i, p)| Some(i) != moving && (p.room,p.x,p.y) == (item.room,item.x,item.y)) {
            return Err("That tile is occupied.");
        }
        if let Some(i) = moving {
            let old = self.items.get_mut(i).ok_or("Choose an item to move.")?;
            *old = Furnishing { kind:old.kind, ..item };
        } else {
            if self.items.len() >= 48 { return Err("The office holds 48 decorations."); }
            self.coins = self.coins.checked_sub(10).ok_or("Earn 10 coins to place an item.")?;
            self.items.push(item);
        }
        Ok(())
    }
}
