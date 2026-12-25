//! A separate conversation keeps project settings, never the original transcript or provider threads.
use super::*;
use crate::work::SessionProposal;

impl Engine {
    fn session_project(&self, i: usize) -> Result<&Session, String> {
        let s = self.sessions.get(i).ok_or("This chat no longer exists.")?;
        if s.cfg.talk
            || s.archived
            || util::is_talk_dir(&s.cwd)
            || util::design_preview()
            || !std::path::Path::new(&s.cwd).is_dir()
        {
            return Err("Open an active project chat to start a separate session.".into());
        }
        Ok(s)
    }

    pub(super) fn propose_session(
        &mut self,
        i: usize,
        agent: Agent,
        args: &Value,
    ) -> Result<Value, String> {
        let s = self.session_project(i)?;
        let run = &s.run[agent.i()];
        if !s.busy(agent)
            || run.stopping
            || !self.team().contains(&agent)
            || (agent.api().is_some() && self.set.api_text_only.contains(&agent))
        {
            return Err("Session proposals require an active agent turn.".into());
        }
        let title = args["title"].as_str().unwrap_or("").trim();
        let task = args["task"].as_str().unwrap_or("").trim();
        if title.is_empty()
            || title.chars().count() > 90
            || task.is_empty()
            || task.chars().count() > 8000
        {
            return Err("Provide a short title (90 characters) and a standalone task (up to 8000 characters).".into());
        }
        let receipt = |id: &str| json!({"structured":{"proposal_id":id,"status":"awaiting_user_approval","started":false}});
        if let Some(p) = s
            .work
            .session_proposals
            .iter()
            .find(|p| p.task == task && p.project == s.cwd)
        {
            return Ok(receipt(&p.id));
        }
        if s.work.session_proposals.len() >= MAX_SUBAGENTS {
            return Err("This chat already has ten pending proposals.".into());
        }
        let id = uuid::Uuid::new_v4().simple().to_string();
        let proposal = SessionProposal {
            id: id.clone(),
            agent,
            title: util::one_line(title, 90),
            task: task.into(),
            project: s.cwd.clone(),
        };
        self.sessions[i].work.session_proposals.push(proposal);
        if !self.persist_work(i) {
            self.sessions[i].work.session_proposals.pop();
            return Err("Could not save the proposal.".into());
        }
        self.sounds.push(crate::sounds::Cue::Session);
        self.attention = true;
        self.sessions[i].unread = true;
        Ok(receipt(&id))
    }

    pub fn decide_session(
        &mut self,
        i: usize,
        id: &str,
        start: bool,
    ) -> Result<Option<String>, String> {
        let s = self.sessions.get(i).ok_or("Chat unavailable.")?;
        let n = s
            .work
            .session_proposals
            .iter()
            .position(|p| p.id == id)
            .ok_or("This proposal was already handled.")?;
        let p = s.work.session_proposals[n].clone();
        if !start {
            self.sessions[i].work.session_proposals.remove(n);
            if !self.persist_work(i) {
                self.sessions[i].work.session_proposals.insert(n, p);
                return Err("Could not dismiss the proposal.".into());
            }
            return Ok(None);
        }
        if p.project != s.cwd {
            return Err("The project changed. Dismiss this suggestion and ask again.".into());
        }
        let out = Outgoing {
            text: p.task,
            files: vec![],
            target: p.agent.target(),
        };
        self.start_linked(i, out, Some((n, p.title))).map(Some)
    }

    pub fn send_separately(&mut self, i: usize, out: Outgoing) -> Result<String, String> {
        self.start_linked(i, out, None)
    }

    fn start_linked(
        &mut self,
        i: usize,
        out: Outgoing,
        proposal: Option<(usize, String)>,
    ) -> Result<String, String> {
        let parent = self.session_project(i)?;
        let team = self.team();
        let agents = out.target.agents();
        if agents.is_empty() || agents.iter().any(|a| !team.contains(a)) {
            return Err("Select an enabled agent for the new session.".into());
        }
        if out.text.trim().is_empty() && out.files.is_empty() {
            return Err("Enter a task for the new session.".into());
        }
        let mut cfg = parent.cfg.clone();
        cfg.target = out.target;
        cfg.flow = Flow::Chat;
        cfg.lead = agents[0];
        cfg.copies.clear();
        cfg.forked = false;
        cfg.pinned.clear();
        for a in Agent::ALL {
            cfg.of_mut(a).active_skills.clear();
        }
        let mut work = WorkState {
            parent_session: Some(parent.id.clone()),
            ..Default::default()
        };
        let title = proposal
            .as_ref()
            .map(|(_, t)| t.clone())
            .unwrap_or_else(|| util::one_line(&out.text, 65));
        let preview = util::one_line(&out.text, 100);
        let mut prompt = Prompt::new(out);
        prompt.mode = Some(Flow::Chat);
        work.queue.push_back(prompt);
        let now = util::now();
        let id = uuid::Uuid::new_v4().simple().to_string();
        let row = Row {
            id: id.clone(),
            title,
            cwd: parent.cwd.clone(),
            pinned: false,
            archived: false,
            created: now,
            updated: now,
            ids: Default::default(),
            seen: [0; N],
            cfg,
            preview,
            work: Some(work),
        };
        let updated = proposal.as_ref().map(|(n, _)| {
            let mut changed = parent.to_row(true);
            changed.work.as_mut().unwrap().session_proposals.remove(*n);
            changed
        });
        self.store
            .save_rows(&row, &[], updated.as_ref())
            .map_err(|err| format!("Could not save the new session. {err}"))?;
        if let Some((n, _)) = proposal {
            self.sessions[i].work.session_proposals.remove(n);
        }
        let mut child = Session::from_row(row);
        child.loaded = true;
        // Existing session indices remain valid for the rest of this UI frame.
        let j = self.sessions.len();
        self.sessions.push(child);
        self.watch_project(j);
        self.pump(j);
        Ok(id)
    }

    pub fn linked_chats(&self, i: usize) -> impl Iterator<Item = (&Session, bool)> {
        let current = &self.sessions[i];
        self.sessions.iter().filter_map(move |s| {
            if s.archived || s.cwd != current.cwd {
                return None;
            }
            let parent = current.work.parent_session.as_ref() == Some(&s.id);
            (parent || s.work.parent_session.as_ref() == Some(&current.id)).then_some((s, parent))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::engine;

    #[test]
    fn session_proposal_waits_for_approval_and_only_starts_once() {
        let (mut e, _rx, parent) = engine();
        let a = Agent::Claude;
        let args = json!({"title":"Map lighting","task":"Check lighting in the lobby. Only edit this map."});
        assert!(e.propose_session(0, a, &args).is_err());
        e.sessions[0].run[a.i()].state = State::Working;
        e.sessions[0].cfg.game_development = true;
        e.sessions[0].cfg.pinned.push("old".into());
        e.sessions[0].cfg.of_mut(a).model = "fixture-model".into();
        e.sessions[0].cfg.of_mut(a).perm = "plan".into();
        e.sessions[0].draft = "Unsent draft".into();
        e.sessions[0].notice(Author::System, "Unrelated task", false);
        let (reply, rx) = std::sync::mpsc::channel();
        e.handle(Msg::Hub(HubReq {
            session: parent.clone(),
            agent: a,
            tool: "propose_session".into(),
            args: args.clone(),
            reply,
        }));
        let response = rx.try_recv().unwrap();
        assert_eq!(response["structured"]["started"], false);
        assert_eq!(e.propose_session(0, a, &args).unwrap(), response);
        let proposal = response["structured"]["proposal_id"].as_str().unwrap();
        let rows = e.store.sessions().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].work.as_ref().unwrap().session_proposals.len(), 1);
        assert!(e.sessions[0].work.queue.is_empty());
        // Reload the persisted chat before approving.
        let (mut restored, _rx, _) = engine();
        restored.sessions[0] = Session::from_row(rows.into_iter().next().unwrap());
        assert_eq!(restored.sessions[0].work.session_proposals[0].id, proposal);
        let id = e.decide_session(0, proposal, true).unwrap().unwrap();
        assert!(e.decide_session(0, proposal, true).is_err());
        assert_eq!(e.sessions.len(), 2);
        assert_eq!(e.sessions[0].draft, "Unsent draft");
        assert!(e.sessions[0].busy(a));
        let j = e.idx(&id).unwrap();
        let child = &e.sessions[j];
        assert_eq!(child.cwd, e.sessions[0].cwd);
        assert_eq!(child.cfg.target, a.target());
        assert!(child.cfg.game_development && child.cfg.pinned.is_empty());
        assert_eq!(child.cfg.of(a).model, "fixture-model");
        assert_eq!(child.cfg.of(a).perm, "plan");
        assert!(matches!(&child.items[0].body,Body::Text {text,..} if text==&args["task"]));
        assert_eq!(e.linked_chats(j).next().unwrap().0.id, parent);
        assert_eq!(e.linked_chats(0).next().unwrap().0.id, id);
        assert!(
            e.store.sessions().unwrap().iter().all(|r| r
                .work
                .as_ref()
                .unwrap()
                .session_proposals
                .is_empty())
        );
    }

    #[test]
    fn reject_session_or_send_directly_with_attachments() {
        let (mut e, _rx, _) = engine();
        let a = Agent::Claude;
        e.sessions[0].run[a.i()].state = State::Working;
        let args = json!({"title":"Inspect","task":"Review the UI"});
        e.sessions[0].cfg.talk = true;
        assert!(e.propose_session(0, a, &args).is_err());
        e.sessions[0].cfg.talk = false;
        let response = e.propose_session(0, a, &args).unwrap();
        let p = response["structured"]["proposal_id"].as_str().unwrap();
        assert!(e.decide_session(0, p, false).unwrap().is_none());
        assert_eq!(e.sessions.len(), 1);
        assert!(e.decide_session(0, p, true).is_err());
        let id = e
            .send_separately(
                0,
                Outgoing {
                    text: "Study this".into(),
                    files: vec!["test.png".into()],
                    target: a.target(),
                },
            )
            .unwrap();
        let child = &e.sessions[e.idx(&id).unwrap()];
        assert!(matches!(&child.items[0].body,Body::Text {files,..} if files==&["test.png"]));
        assert!(e.sessions[0].items.is_empty());
    }
}
