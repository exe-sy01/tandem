//! Workflows taken from multi-agent harnesses and made to work for every agent:
//! Answer & combine (parallel answers, then one synthesis), Fix until green (checks on each
//! snapshot until they pass), and the plan's task board (approved plan steps run as dependent
//! tasks across the team).
use super::*;

impl Engine {
    /// Answer & combine: once every answer is in, the lead combines them.
    pub(super) fn start_merge_if_ready(&mut self, i: usize) -> bool {
        let s = &mut self.sessions[i];
        let Some(m) = s.merge.as_ref().filter(|m| m.waiting == 0) else { return false };
        if m.stopped {
            s.merge = None;
            return false;
        }
        if m.answers.len() < 2 {
            s.merge = None;
            s.notice(Author::System, "Only one answer arrived, so there was nothing to combine.", false);
            return false;
        }
        // Whoever combines should have answered well; the lead unless its own answer failed.
        let lead = if m.answers.iter().any(|(a, _)| *a == m.lead) { m.lead } else { m.answers[0].0 };
        if s.busy(lead) { return false; }
        let m = s.merge.take().unwrap();
        s.notice(Author::System, format!("{} is combining the answers.", lead.name()), false);
        let prompt = merge_prompt(&m, lead);
        self.start_turn(i, lead, prompt, vec![], None);
        true
    }

    /// Fix until green: after the checks on a snapshot, end the loop if they all passed or the
    /// cycles are used up. False means the builder gets another cycle.
    pub(super) fn fix_settled(&mut self, i: usize, id: &str) -> bool {
        let s = &mut self.sessions[i];
        let Some(f) = s.flow.as_ref().filter(|f| f.kind == Flow::Fix) else { return false };
        let runs: Vec<&crate::project::CheckRun> = s.work.checks.iter().filter(|r| r.artifact == id).collect();
        let failed = runs.iter().filter(|r| !r.result.as_ref().is_some_and(|r| r.passed)).count();
        let (message, error) = if runs.is_empty() {
            ("Fix until green stopped: the project has no checks to run.".to_string(), true)
        } else if failed == 0 {
            (format!("All {} checks passed on snapshot {id} after {} {}.", runs.len(), f.step, if f.step == 1 { "cycle" } else { "cycles" }), false)
        } else if f.step >= f.max {
            (format!("{failed} of {} checks still fail on snapshot {id} after {} cycles. The latest results are above.", runs.len(), f.max), true)
        } else {
            return false;
        };
        s.flow = None;
        s.notice(Author::System, message, error);
        true
    }

    /// Run the approved plan as tasks: each step goes to an agent once the steps it needs are done.
    pub fn approve_plan_tasks(&mut self, i: usize) {
        let team = self.team();
        let s = &self.sessions[i];
        let Some(flow) = s.flow.as_ref().filter(|f| f.kind == Flow::Plan && !f.plan.draft.is_empty() && !f.plan.tasks.is_empty()) else { return };
        let (draft, plan_tasks, lead) = (flow.plan.draft.clone(), flow.plan.tasks.clone(), flow.lead);
        let mut workers: Vec<Agent> = flow.team.iter().copied().filter(|a| team.contains(a)).collect();
        if workers.is_empty() { workers = team.clone(); }
        if workers.is_empty() { return self.toast("No agent is available to run the tasks.", true); }
        let artifact = match self.publish_artifact(i, "Approved plan", "markdown", Some(lead), draft.as_bytes()) {
            Ok(artifact) => artifact,
            Err(error) => return self.toast(error, true),
        };
        let ids: HashMap<&str, String> = plan_tasks.iter().map(|t| (t.id.as_str(), uuid::Uuid::new_v4().to_string())).collect();
        let context = util::clip(&draft, 6000);
        let now = util::now();
        let mut assigned=[0usize;N];
        let worker_for=|n:usize,task:&PlanTask,assigned:&mut [usize;N]|{
            let fallback=workers[n%workers.len()];
            let preferred=task.owner.filter(|a|workers.contains(a));
            let chosen=preferred.unwrap_or_else(||{
                if !self.sessions[i].cfg.routing{return fallback}
                let query=format!("{} {}",task.title,task.detail);
                workers.iter().copied().filter(|a|automation::available(&self.limits[a.i()],now)).max_by_key(|a|{
                    let role=format!("{} {}",self.set.strengths[a.i()],self.sessions[i].cfg.of(*a).specialist);
                    (!self.sessions[i].busy(*a),automation::match_score(&query,&role),std::cmp::Reverse(assigned[a.i()]),*a==fallback)
                }).unwrap_or(fallback)
            });
            assigned[chosen.i()]+=1;
            chosen
        };
        let tasks: Vec<PeerTask> = plan_tasks.iter().enumerate().map(|(n, t)| PeerTask {
            id: ids[t.id.as_str()].clone(),
            title: util::clip(&format!("{}: {}", t.id, t.title), 140),
            message: format!("{}\n\nThe approved plan, for context:\n{context}", t.detail),
            from: lead,
            to: worker_for(n,t,&mut assigned),
            state: TaskState::Queued, resumed: false, result: String::new(), updated: now,
            after: t.after.iter().filter_map(|d| ids.get(d.as_str()).cloned()).collect(),
            board: Some(artifact.id.clone()),
        }).collect();
        let s = &mut self.sessions[i];
        let count = tasks.len();
        s.work.tasks.extend(tasks);
        s.flow = None;
        s.notice(Author::System, format!("You approved the plan. Artifact {}. Running it as {count} tasks across {}.", artifact.id, join_names(&workers, "and")), false);
        self.persist_work(i);
        self.pump(i);
    }

    /// A plan task can start once every task it depends on is done.
    pub(super) fn deps_done(s: &Session, task: &PeerTask) -> bool {
        task.after.iter().all(|d| s.work.tasks.iter().any(|t| &t.id == d && t.state == TaskState::Completed))
    }

    /// Plan tasks whose prerequisites failed or were cancelled will not start: cancel them, and
    /// those that depend on them in turn.
    pub(super) fn cancel_blocked_tasks(&mut self, i: usize) {
        let mut boards = vec![];
        loop {
            let s = &mut self.sessions[i];
            let blocked = s.work.tasks.iter().enumerate().find_map(|(n, t)| {
                if t.state != TaskState::Queued { return None; }
                let dep = t.after.iter().find_map(|d| s.work.tasks.iter().find(|x| &x.id == d && matches!(x.state, TaskState::Failed | TaskState::Cancelled)))?;
                Some((n, dep.title.clone()))
            });
            let Some((n, dep)) = blocked else { break };
            let t = &mut s.work.tasks[n];
            t.state = TaskState::Cancelled;
            t.result = format!("Not started, because “{dep}” did not complete.");
            t.updated = util::now();
            boards.extend(t.board.clone());
        }
        if !boards.is_empty() {
            self.persist_work(i);
            boards.dedup();
            for b in boards { self.board_report(i, &b); }
        }
    }

    /// Say how the plan's tasks went once the last of them has settled.
    pub(super) fn board_report(&mut self, i: usize, board: &str) {
        let s = &mut self.sessions[i];
        let tasks: Vec<&PeerTask> = s.work.tasks.iter().filter(|t| t.board.as_deref() == Some(board)).collect();
        if tasks.is_empty() || tasks.iter().any(|t| !t.state.settled()) { return; }
        let done = tasks.iter().filter(|t| t.state == TaskState::Completed).count();
        let error = done < tasks.len();
        let rest = if error { format!(" The others did not finish: {}.", tasks.iter().filter(|t| t.state != TaskState::Completed).map(|t| t.title.as_str()).collect::<Vec<_>>().join("; ")) } else { String::new() };
        s.notice(Author::System, format!("The plan's tasks are finished: {done} of {} completed.{rest}", tasks.len()), error);
    }

    /// The prompt for a task from the plan's board, with what the tasks before it found.
    pub(super) fn board_task_prompt(&self, i: usize, task: &PeerTask) -> String {
        let s = &self.sessions[i];
        let before = task.after.iter().filter_map(|d| s.work.tasks.iter().find(|t| &t.id == d))
            .map(|t| format!("- {} ({}): {}", t.title, t.to.name(), util::clip(&t.result, 1500))).collect::<Vec<_>>().join("\n");
        let before = if before.is_empty() { String::new() } else { format!("\n\nWhat the tasks it depends on reported:\n{before}") };
        let others = s.work.tasks.iter().filter(|t| t.board == task.board && t.id != task.id && t.state == TaskState::Running)
            .map(|t| format!("{} ({})", t.title, t.to.name())).collect::<Vec<_>>();
        let others = if others.is_empty() { String::new() } else { format!(" Running at the same time: {}. Coordinate with tell_partner before touching the same files.", others.join("; ")) };
        format!(
            "[Task {} from the plan the user approved. ID: {}]\n{}{before}\n\n(Do only this task; other tasks of the plan go to other turns.{others} {}Check your work, then report what you changed and what you checked with complete_task or in your final reply.)",
            task.title, task.id, task.message,
            if task.resumed { "This task was interrupted: inspect existing work before continuing. " } else { "" }
        )
    }
}

fn merge_prompt(m: &MergeRun, lead: Agent) -> String {
    let answers = m.answers.iter().map(|(a, text)| format!("### {}{}\n{text}", a.name(), if *a == lead { " (you)" } else { "" })).collect::<Vec<_>>().join("\n\n");
    format!(
        "The user asked:\n{}\n\nEach of you answered independently, without seeing the others:\n\n{answers}\n\n[Combine these into one answer for the user. Say once what they agree on. Where they differ, decide which is right, or what would settle it, and say why. Keep anything important that only one of them noticed. Credit a point to its author only where that helps. This turn only combines the answers: do not redo the work or change files.]",
        m.task
    )
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    #[test]
    fn answers_are_combined_by_the_lead_once_all_are_in() {
        let (mut e, _rx, id) = four_agents();
        e.sessions[0].cfg.flow = Flow::Merge;
        e.sessions[0].cfg.lead = Agent::Codex;
        e.send(&id, Outgoing { text: "Which cache should we use?".into(), files: vec![], target: Target::of(&[Agent::Claude, Agent::Codex]) });
        assert!(e.sessions[0].merge.is_some() && e.sessions[0].flow.is_none());
        reply(&mut e, Agent::Claude, "Use an LRU cache.");
        assert!(e.sessions[0].merge.as_ref().is_some_and(|m| m.waiting != 0));
        reply(&mut e, Agent::Codex, "Use a TTL cache.");
        assert!(e.sessions[0].merge.is_none());
        let s = &e.sessions[0];
        assert!(s.items.iter().any(|i| matches!(&i.body, Body::Notice { text, .. } if text == "ChatGPT is combining the answers.")));
        assert!(s.busy(Agent::Codex) && !s.busy(Agent::Claude));
        let p = s.run[Agent::Codex.i()].pending.as_ref().map(|p| p.0.clone()).unwrap_or_default();
        assert!(p.contains("### Claude\nUse an LRU cache.") && p.contains("### ChatGPT (you)\nUse a TTL cache.") && p.contains("Combine these"), "{p}");
    }

    #[test]
    fn one_answer_or_a_stop_combines_nothing() {
        let (mut e, _rx, id) = four_agents();
        e.sessions[0].cfg.flow = Flow::Merge;
        e.send(&id, Outgoing { text: "q".into(), files: vec![], target: Target::of(&[Agent::Claude, Agent::Codex]) });
        reply(&mut e, Agent::Claude, "An answer.");
        reply(&mut e, Agent::Codex, "");
        assert!(e.sessions[0].merge.is_none() && !e.sessions[0].any_busy());
        assert!(e.sessions[0].items.iter().any(|i| matches!(&i.body, Body::Notice { text, .. } if text.contains("nothing to combine"))));
        e.send(&id, Outgoing { text: "again".into(), files: vec![], target: Target::of(&[Agent::Claude, Agent::Codex]) });
        e.stop(&id);
        assert!(e.sessions[0].merge.is_none());
    }

    #[test]
    fn fix_until_green_needs_checks_and_loops_until_they_pass() {
        let (mut e, _rx, id) = four_agents();
        e.sessions[0].cfg.flow = Flow::Fix;
        e.sessions[0].cfg.rounds = 3;
        let (worker, _jobs) = std::sync::mpsc::channel();
        e.snap = Some(worker);
        e.send(&id, Outgoing { text: "make the tests pass".into(), files: vec![], target: Agent::Claude.target() });
        assert!(e.sessions[0].flow.is_none() && !e.sessions[0].any_busy());
        assert!(e.sessions[0].items.iter().any(|i| matches!(&i.body, Body::Notice { text, error: true, .. } if text.contains("Add at least one check"))));

        let check = crate::project::Check { name: "tests".into(), program: "cargo".into(), arguments: "test".into() };
        let cwd = e.sessions[0].cwd.clone();
        e.set.project_presets.insert(crate::project::key(&cwd), crate::project::Preset { checks: vec![check.clone()], ..Default::default() });
        e.send(&id, Outgoing { text: "make the tests pass".into(), files: vec![], target: Target::of(&[Agent::Claude, Agent::Codex]) });
        let f = e.sessions[0].flow.as_ref().unwrap();
        assert_eq!((f.kind, f.team.clone(), f.max), (Flow::Fix, vec![e.sessions[0].cfg.lead], 3));
        assert!(flow_prompt(f).contains("Fix until green. You work on this alone"));

        // A snapshot whose check failed goes back to the builder with the output.
        let run = |e: &mut Engine, artifact: &str, passed: bool| {
            let f = e.sessions[0].flow.as_mut().unwrap();
            let mut h = sample_review_handoff();
            h.artifact.id = artifact.into();
            f.review.handoff = Some(h);
            f.review.waiting_for_turn = true;
            f.step += 1;
            let lead = f.lead;
            e.sessions[0].run[lead.i()] = Default::default();
            e.sessions[0].work.checks.push(crate::project::CheckRun { id: artifact.into(), artifact: artifact.into(), revision: "r".into(), check: check.clone(),
                result: Some(crate::project::CheckResult { exit_code: Some(if passed { 0 } else { 1 }), passed, output: format!("output of {artifact}"), elapsed_ms: 1 }) });
            e.pump(0);
        };
        run(&mut e, "a1", false);
        let lead = e.sessions[0].cfg.lead;
        let p = e.sessions[0].run[lead.i()].pending.as_ref().map(|p| p.0.clone()).unwrap_or_default();
        assert!(e.sessions[0].flow.is_some() && p.contains("cycle 2 of up to 3") && p.contains("output of a1"), "{p}");
        run(&mut e, "a2", true);
        assert!(e.sessions[0].flow.is_none());
        assert!(e.sessions[0].items.iter().any(|i| matches!(&i.body, Body::Notice { text, .. } if text == "All 1 checks passed on snapshot a2 after 2 cycles.")));
    }

    #[test]
    fn fix_until_green_stops_when_the_cycles_run_out() {
        let (mut e, _rx, _) = four_agents();
        let check = crate::project::Check { name: "tests".into(), program: "cargo".into(), arguments: String::new() };
        let cwd = e.sessions[0].cwd.clone();
        e.set.project_presets.insert(crate::project::key(&cwd), crate::project::Preset { checks: vec![check.clone()], ..Default::default() });
        e.sessions[0].flow = Some(FlowRun { kind: Flow::Fix, task: "t".into(), images: vec![], step: 2, max: 2, expect: Agent::Claude, lead: Agent::Claude, team: vec![Agent::Claude], agreed: [false; N], review: ReviewFlow::default(), plan: Default::default() });
        let f = e.sessions[0].flow.as_mut().unwrap();
        f.review.handoff = Some(sample_review_handoff());
        f.review.waiting_for_turn = true;
        e.sessions[0].work.checks.push(crate::project::CheckRun { id: "c".into(), artifact: "abc".into(), revision: "r".into(), check,
            result: Some(crate::project::CheckResult { exit_code: Some(1), passed: false, output: "fail".into(), elapsed_ms: 1 }) });
        e.pump(0);
        assert!(e.sessions[0].flow.is_none() && !e.sessions[0].busy(Agent::Claude));
        assert!(e.sessions[0].items.iter().any(|i| matches!(&i.body, Body::Notice { text, error: true, .. } if text.contains("still fail on snapshot abc after 2 cycles"))));
    }

    fn plan_ready(e: &mut Engine) {
        let mut plan: super::planning::PlanRoom = serde_json::from_value(json!({"active":"Synthesis"})).unwrap();
        plan.draft = String::new();
        e.sessions[0].flow = Some(FlowRun { kind: Flow::Plan, task: "Add a parser".into(), images: vec![], step: 3, max: 9, expect: Agent::Claude, lead: Agent::Claude,
            team: vec![Agent::Claude, Agent::Codex, Agent::Grok], agreed: [false; N], review: ReviewFlow::default(), plan });
        e.sessions[0].run[Agent::Claude.i()].planning = true;
        e.sessions[0].run[Agent::Claude.i()].state = State::Working;
    }

    fn tasks() -> Value {
        json!({"tasks":[
            {"id":"T1","title":"Write the parser","detail":"Parse the format; tests pass."},
            {"id":"T2","title":"Wire it in","depends_on":["T1"],"owner":"ChatGPT"},
            {"id":"T3","title":"Document the format","owner":"Grok"},
        ]})
    }

    fn task<'a>(e: &'a Engine, title: &str) -> &'a PeerTask {
        e.sessions[0].work.tasks.iter().find(|t| t.title.starts_with(title)).unwrap()
    }

    #[test]
    fn plan_tasks_are_checked_and_only_set_while_writing_the_plan() {
        let (mut e, _rx, _) = four_agents();
        assert!(e.plan_tasks(0, Agent::Claude, &tasks()).is_err());
        plan_ready(&mut e);
        assert!(e.plan_tasks(0, Agent::Codex, &tasks()).is_err(), "only the agent writing the plan");
        let later = json!({"tasks":[{"id":"A","title":"a","depends_on":["B"]},{"id":"B","title":"b"}]});
        assert!(e.plan_tasks(0, Agent::Claude, &later).unwrap_err().contains("listed before it"));
        assert!(e.plan_tasks(0, Agent::Claude, &json!({"tasks":[{"id":"A","title":"a"},{"id":"a","title":"b"}]})).is_err());
        assert!(e.plan_tasks(0, Agent::Claude, &json!({"tasks":[]})).is_err());
        assert!(e.plan_tasks(0, Agent::Claude, &tasks()).is_ok());
        let t = &e.sessions[0].flow.as_ref().unwrap().plan.tasks;
        assert_eq!((t.len(), t[1].after.clone(), t[1].owner, t[0].owner), (3, vec!["T1".to_string()], Some(Agent::Codex), None));
        assert!(crate::hub::tools("w").iter().any(|t| t["name"] == "plan_tasks"));
    }

    #[test]
    fn the_plans_tasks_run_in_dependency_order_across_the_team() {
        let (mut e, _rx, _) = four_agents();
        plan_ready(&mut e);
        e.plan_tasks(0, Agent::Claude, &tasks()).unwrap();
        e.sessions[0].run[Agent::Claude.i()] = Default::default();
        e.sessions[0].flow.as_mut().unwrap().plan.draft = "# Plan\n1. Parser".into();
        e.approve_plan_tasks(0);
        assert!(e.sessions[0].flow.is_none());
        assert!(e.sessions[0].work.artifacts.iter().any(|a| a.title == "Approved plan"));
        // T1 and T3 start together; T2 waits for T1.
        assert_eq!((task(&e, "T1").state, task(&e, "T1").to), (TaskState::Running, Agent::Claude));
        assert_eq!((task(&e, "T3").state, task(&e, "T3").to), (TaskState::Running, Agent::Grok));
        assert_eq!(task(&e, "T2").state, TaskState::Queued);
        assert!(!e.sessions[0].busy(Agent::Codex));
        let p = e.sessions[0].run[Agent::Claude.i()].pending.as_ref().unwrap().0.clone();
        assert!(p.contains("Task T1: Write the parser from the plan") && p.contains("The approved plan, for context"), "{p}");
        // Whoever starts second hears who is already working, to keep off the same files.
        let p = e.sessions[0].run[Agent::Grok.i()].pending.as_ref().unwrap().0.clone();
        assert!(p.contains("Running at the same time: T1: Write the parser (Claude)"), "{p}");
        reply(&mut e, Agent::Claude, "Parser written; 4 tests pass.");
        assert_eq!(task(&e, "T1").state, TaskState::Completed);
        assert_eq!((task(&e, "T2").state, task(&e, "T2").to), (TaskState::Running, Agent::Codex));
        let p = e.sessions[0].run[Agent::Codex.i()].pending.as_ref().unwrap().0.clone();
        assert!(p.contains("What the tasks it depends on reported") && p.contains("Parser written; 4 tests pass."), "{p}");
        reply(&mut e, Agent::Grok, "Documented.");
        assert!(!e.sessions[0].items.iter().any(|i| matches!(&i.body, Body::Notice { text, .. } if text.starts_with("The plan's tasks are finished"))));
        reply(&mut e, Agent::Codex, "Wired in.");
        assert!(e.sessions[0].items.iter().any(|i| matches!(&i.body, Body::Notice { text, error: false, .. } if text == "The plan's tasks are finished: 3 of 3 completed.")));
    }

    #[test]
    fn a_failed_task_cancels_the_tasks_that_need_it() {
        let (mut e, _rx, _) = four_agents();
        plan_ready(&mut e);
        e.plan_tasks(0, Agent::Claude, &tasks()).unwrap();
        e.sessions[0].run[Agent::Claude.i()] = Default::default();
        e.sessions[0].flow.as_mut().unwrap().plan.draft = "# Plan".into();
        e.approve_plan_tasks(0);
        reply(&mut e, Agent::Claude, "");
        assert_eq!(task(&e, "T1").state, TaskState::Failed);
        assert_eq!(task(&e, "T2").state, TaskState::Cancelled);
        assert!(task(&e, "T2").result.contains("did not complete") && !e.sessions[0].busy(Agent::Codex));
        reply(&mut e, Agent::Grok, "Documented.");
        assert!(e.sessions[0].items.iter().any(|i| matches!(&i.body, Body::Notice { text, error: true, .. } if text.starts_with("The plan's tasks are finished: 1 of 3 completed."))));
    }
}
