use super::*;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PlanRoom {
    pub questions: Vec<PlanQuestion>,
    notes: Vec<(Agent, String)>,
    next: usize,
    /// How many have had their turn to ask questions, which comes before any planning.
    asked: usize,
    active: Option<PlanTurn>,
    pub draft: String,
    /// The plan split into steps that can run as tasks, from the synthesis.
    pub tasks: Vec<PlanTask>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PlanTask {
    pub id: String,
    pub title: String,
    pub detail: String,
    /// Steps that must be done first, by ID.
    pub after: Vec<String>,
    pub owner: Option<Agent>,
}

/// Steps in order, each depending only on earlier ones, so they can never wait on each other.
fn parse_tasks(args: &Value, team: &[Agent]) -> Result<Vec<PlanTask>, String> {
    let list = args["tasks"].as_array().filter(|l| !l.is_empty() && l.len() <= 20).ok_or("Give between 1 and 20 tasks.")?;
    let mut tasks: Vec<PlanTask> = vec![];
    for t in list {
        let id = t["id"].as_str().unwrap_or("").trim();
        let title = t["title"].as_str().unwrap_or("").trim();
        let detail = t["detail"].as_str().unwrap_or("").trim();
        if id.is_empty() || id.len() > 16 || title.is_empty() || title.len() > 120 || detail.len() > 4000 {
            return Err("Each task needs an ID of up to 16 characters, a title of up to 120, and details of up to 4,000.".into());
        }
        if tasks.iter().any(|x| x.id.eq_ignore_ascii_case(id)) { return Err(format!("Task ID {id} is used twice.")); }
        let mut after = vec![];
        for d in t["depends_on"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let known = tasks.iter().find(|x| x.id.eq_ignore_ascii_case(d)).ok_or_else(|| format!("Task {id} depends on {d}, which must be listed before it."))?;
            if !after.contains(&known.id) { after.push(known.id.clone()); }
        }
        let owner = t["owner"].as_str().and_then(Agent::named).filter(|a| team.contains(a));
        let detail = if detail.is_empty() { title } else { detail };
        tasks.push(PlanTask { id: id.into(), title: title.into(), detail: detail.into(), after, owner });
    }
    Ok(tasks)
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
enum PlanTurn { Questions, Contribution, FollowUp(String), Synthesis }

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PlanQuestion {
    pub id: String,
    pub parent: Option<String>,
    pub agent: Agent,
    pub question: String,
    pub options: Vec<String>,
    pub answer: Option<String>,
    followed_up: bool,
    pub depth: usize,
}

impl PlanRoom {
    fn status(&self) -> Value {
        json!({"questions":self.questions,"contributions":self.notes,"draft":self.draft,
            "tasks":self.tasks,
        "status":if !self.draft.is_empty() { "awaiting_approval" } else if self.active.is_some() { "planning" } else { "awaiting_answers" }})
    }

    fn ask(&mut self, agent: Agent, args: &Value) -> Result<Value, String> {
        let question = args["question"].as_str().unwrap_or("").trim();
        if question.is_empty() || question.len() > 1600 || self.questions.len() >= 32 {
            return Err("Questions require text up to 1,600 bytes. A plan supports up to 32 questions.".into());
        }
        let parent = args["parent_id"].as_str().map(str::to_owned);
        let depth = match &parent {
            None => 0,
            Some(id) => {
                let node = self.questions.iter().find(|q| &q.id == id && q.answer.is_some())
                    .ok_or("Choose an answered plan question as the parent.")?;
                if node.depth >= 4 { return Err("This question branch has reached its depth limit.".into()); }
                node.depth + 1
            }
        };
        if let Some(existing) = self.questions.iter().find(|q| q.parent == parent && q.question.eq_ignore_ascii_case(question)) {
            return Ok(json!({"id":existing.id,"already_asked":true}));
        }
        let id = uuid::Uuid::new_v4().simple().to_string();
        let options = args["options"].as_array().into_iter().flatten().filter_map(Value::as_str)
            .map(str::trim).filter(|s| !s.is_empty()).take(5).map(|s| util::clip(s, 160)).collect();
        self.questions.push(PlanQuestion { id:id.clone(), parent, agent, question:question.into(), options, answer:None, followed_up:false, depth });
        Ok(json!({"id":id,"message":"Question shown to the user. Continue planning and finish this turn. Tandem will route the answer back to you."}))
    }
}

impl Engine {
    pub(super) fn plan_status(&self, i: usize) -> Option<Value> {
        self.sessions[i].flow.as_ref().filter(|flow| flow.kind == Flow::Plan)
            .map(|flow| flow.plan.status())
    }

    pub(super) fn ask_plan(&mut self, i: usize, agent: Agent, args: &Value) -> Result<Value, String> {
        if !self.sessions[i].run[agent.i()].planning || !self.sessions[i].busy(agent) {
            return Err("Only an agent in a running Plan together turn can ask a plan question.".into());
        }
        let flow = self.sessions[i].flow.as_mut().filter(|flow| flow.kind == Flow::Plan && flow.expect == agent)
            .ok_or("This shared plan is no longer running.")?;
        let response = flow.plan.ask(agent, args)?;
        self.sessions[i].unread = true;
        self.sounds.push(crate::sounds::Cue::Question);
        self.attention = true;
        self.checkpoint_flow(i);
        Ok(json!({"structured":response}))
    }

    /// The synthesis splits the plan into tasks that can run across the team.
    pub(super) fn plan_tasks(&mut self, i: usize, agent: Agent, args: &Value) -> Result<Value, String> {
        let s = &mut self.sessions[i];
        if !s.run[agent.i()].planning || !s.busy(agent) {
            return Err("Only the agent writing the plan can set its tasks.".into());
        }
        let flow = s.flow.as_mut().filter(|f| f.kind == Flow::Plan && f.expect == agent && matches!(f.plan.active, Some(PlanTurn::Synthesis)))
            .ok_or("Set the plan's tasks while you write the final plan.")?;
        flow.plan.tasks = parse_tasks(args, &flow.team)?;
        let n = flow.plan.tasks.len();
        self.checkpoint_flow(i);
        Ok(json!({"structured":{"tasks":n,"message":"Saved. The user can run the plan as these tasks once they approve it."}}))
    }

    pub fn plan_answer(&mut self, i: usize, id: &str, answer: &str) {
        let answer = answer.trim();
        if answer.is_empty() || answer.len() > 4000 { return; }
        let s = &mut self.sessions[i];
        let Some(question) = s.flow.as_mut().filter(|f| f.kind == Flow::Plan)
            .and_then(|f| f.plan.questions.iter_mut().find(|q| q.id == id && q.answer.is_none())) else { return };
        question.answer = Some(answer.into());
        let text = format!("Answer to {}'s plan question “{}”\n\n{answer}", question.agent.name(), question.question);
        s.push(Item::new(Author::User, Body::Text { text, to: None, files: vec![], peer: false }));
        self.checkpoint_flow(i);
        self.pump(i);
    }

    pub(super) fn start_plan_turn(&mut self, i: usize) {
        let s = &mut self.sessions[i];
        let Some(flow) = s.flow.as_mut().filter(|f| f.kind == Flow::Plan && f.plan.draft.is_empty()) else { return };
        if flow.team.iter().any(|a| s.run[a.i()].state != State::Idle) { return; }
        let room = &mut flow.plan;
        if room.active.is_none() {
            let open = room.questions.iter().any(|q| q.answer.is_none());
            if let Some(agent) = flow.team.get(room.asked) {
                room.active = Some(PlanTurn::Questions);
                flow.expect = *agent;
            } else if open {
                // Nobody plans until the user has answered.
                return;
            } else if let Some(agent) = flow.team.get(room.next) {
                room.active = Some(PlanTurn::Contribution);
                flow.expect = *agent;
            } else if let Some(q) = room.questions.iter().find(|q| q.answer.is_some() && !q.followed_up) {
                room.active = Some(PlanTurn::FollowUp(q.id.clone()));
                flow.expect = q.agent;
            } else if room.questions.iter().all(|q| q.answer.is_some()) {
                room.active = Some(PlanTurn::Synthesis);
                flow.expect = flow.lead;
            } else {
                return;
            }
        }
        let turn = room.active.as_ref().unwrap();
        let instruction = match turn {
            PlanTurn::Questions => "Do not plan yet. First find out what you need from the user: ask up to three short, concrete questions with plan_ask, each one whose answer would change the plan, with options where they help. Skip anything a teammate already asked. Then finish with one line saying what you asked, or that you need nothing.",
            PlanTurn::Contribution => "Contribute your own approach, constraints, trade-offs, and concrete checks. Ask the user only questions whose answers change the plan.",
            PlanTurn::FollowUp(_) => "Incorporate the user's answer. If it raises another consequential question, ask it using the answered question's ID as parent_id.",
            PlanTurn::Synthesis => "Produce one actionable Markdown plan for the user to review. Include scope, steps, decisions, and acceptance checks. Ask any remaining blocking question through plan_ask. If the work splits into separate pieces, also call plan_tasks with those steps as tasks: a short ID, a title, what done means, the earlier tasks each depends on, and the teammate best suited to it. Tasks that do not depend on each other run at the same time, so keep tasks that touch the same files in sequence.",
        };
        let notes = room.notes.iter().rev().take(10)
            .map(|(agent, note)| format!("{}: {}", agent.name(), util::clip(note, 1600)))
            .collect::<Vec<_>>().join("\n\n");
        let questions = room.questions.iter().map(|q| {
            let followup = matches!(turn, PlanTurn::FollowUp(id) if id == &q.id);
            format!("[{}] {} asks {}\n{}", q.id, q.agent.name(), util::clip(&q.question, if followup { 1600 } else { 350 }),
                util::clip(q.answer.as_deref().unwrap_or("Awaiting user"), if followup { 4000 } else { 650 }))
        }).collect::<Vec<_>>().join("\n");
        let prompt = format!("The user requested a shared plan for:\n{}\n\n{instruction}\nThis turn is planning only. Keep the project files read-only. Use plan_ask with question, optional options, and optional parent_id. The tool collects an answer asynchronously, so continue and finish your turn. Publish substantial planning documents with artifact_create when useful.\n\nTeam contributions:\n{notes}\n\nQuestions and user answers:\n{questions}", flow.task);
        let agent = flow.expect;
        let images = if matches!(turn, PlanTurn::Contribution | PlanTurn::Questions) { flow.images.clone() } else { Vec::new() };
        self.checkpoint_flow(i);
        self.sessions[i].run[agent.i()].planning = true;
        self.start_turn(i, agent, prompt, images, None);
    }

    pub(super) fn finish_plan_turn(&mut self, i: usize, agent: Agent, text: &str, error: Option<&str>) {
        let Some(flow) = self.sessions[i].flow.as_mut().filter(|f| f.kind == Flow::Plan && f.expect == agent) else { return };
        let room = &mut flow.plan;
        let Some(turn) = room.active.take() else { return };
        flow.step += 1;
        let contribution = if let Some(error) = error {
            format!("Contribution unavailable: {error}")
        } else { clean_tags(text) };
        match &turn {
            PlanTurn::Questions => room.asked += 1,
            PlanTurn::Contribution => room.next += 1,
            PlanTurn::FollowUp(id) => {
                if let Some(q) = room.questions.iter_mut().find(|q| &q.id == id) { q.followed_up = true; }
            }
            PlanTurn::Synthesis if room.questions.iter().all(|q| q.answer.is_some() && q.followed_up) => {
                if error.is_none() { self.sounds.push(crate::sounds::Cue::Plan); }
                room.draft = if error.is_none() && !contribution.trim().is_empty() {
                    util::clip(&contribution, 24_000)
                } else {
                    let body = room.notes.iter().map(|(a, n)| format!("## {}\n\n{n}", a.name())).collect::<Vec<_>>().join("\n\n");
                    format!("# Draft plan\n\nThe synthesis turn could not finish. Review the collected contributions before building.\n\n{body}")
                };
            }
            PlanTurn::Synthesis => {}
        }
        if !contribution.is_empty() && !matches!(turn, PlanTurn::Synthesis | PlanTurn::Questions) {
            room.notes.push((agent, util::clip(&contribution, 3200)));
        }
        self.checkpoint_flow(i);
    }

    pub fn approve_plan(&mut self, i: usize, build: bool) {
        let s = &self.sessions[i];
        let Some(flow) = s.flow.as_ref().filter(|f| f.kind == Flow::Plan && !f.plan.draft.is_empty()) else { return };
        let (draft, target, task, lead) = (flow.plan.draft.clone(), Target::of(&flow.team), flow.task.clone(), flow.lead);
        let artifact = match self.publish_artifact(i, "Approved plan", "markdown", Some(lead), draft.as_bytes()) {
            Ok(artifact) => artifact,
            Err(error) => return self.toast(error, true),
        };
        let s = &mut self.sessions[i];
        s.flow = None;
        s.notice(Author::System, format!("You approved the plan. Artifact {}", artifact.id), false);
        if build {
            let mut prompt = Prompt::new(Outgoing { text: format!("Implement the approved plan for:\n{task}\n\n{draft}"),
                files: vec![], target });
            prompt.mode = Some(if target.many() { Flow::Review } else { Flow::Parallel });
            s.work.queue.push_front(prompt);
        }
        self.persist_work(i);
        self.pump(i);
    }
}
