//! Opt-in routing, recovery and scheduled prompts. All dispatch goes through the durable queue.
use super::*;
use crate::work::Schedule;

pub(super) fn available(limits: &[LimitWindow], now: i64) -> bool {
    !limits
        .iter()
        .any(|w| w.used >= 100. && (w.resets == 0 || w.resets > now))
}
pub(super) fn match_score(query: &str, role: &str) -> usize {
    let q = crate::context::words(query);
    let r = crate::context::words(role);
    let mut score = q.intersection(&r).count() * 4;
    for group in [
        "test tests debug debugging bug crash fix regression qa",
        "review verify audit reviewer correctness",
        "implement code coding programmer build refactor",
        "design ui interface layout ux css",
        "document docs writing explain research",
    ] {
        if group.split_whitespace().any(|v| q.contains(v))
            && group.split_whitespace().any(|v| r.contains(v))
        {
            score += 2
        }
    }
    score
}
fn failure_kind(error: &str) -> Option<bool> {
    let e = error.to_ascii_lowercase();
    if [
        "returned 429",
        "http 429",
        "rate limit",
        "usage limit",
        "quota exceeded",
        "too many requests",
    ]
    .iter()
    .any(|v| e.contains(v))
    {
        Some(true)
    } else if [
        "timed out",
        "could not be reached",
        "timeout",
        "connection reset",
        "connection closed",
        "stream ended",
        "502 bad gateway",
        "503 service unavailable",
        "network error",
    ]
    .iter()
    .any(|v| e.contains(v))
    {
        Some(false)
    } else {
        None
    }
}
impl Engine {
    pub fn route(&self, i: usize, out: &Outgoing) -> Option<Agent> {
        let s = &self.sessions[i];
        if !s.cfg.routing
            || !out.target.many()
            || s.cfg.flow != Flow::Chat
            || !out.files.is_empty()
            || out.text.starts_with('/')
        {
            return None;
        }
        let team = self.team();
        let order = out.target.agents();
        if order.iter().any(|a| talk::addresses(&out.text, *a)) {
            return None;
        }
        order
            .into_iter()
            .filter(|a| {
                team.contains(a)
                    && self.has_model(*a)
                    && !self.missing(*a)
                    && self.account[a.i()].error.is_empty()
                    && available(&self.limits[a.i()], util::now())
            })
            .max_by_key(|a| {
                let role = format!("{} {}", s.cfg.of(*a).specialist, self.set.strengths[a.i()]);
                (
                    !s.busy(*a),
                    match_score(&out.text, &role),
                    *a == s.cfg.lead,
                    std::cmp::Reverse(a.i()),
                )
            })
    }

    pub(super) fn recovery_prompt(
        &self,
        i: usize,
        a: Agent,
        request: &str,
        error: &str,
    ) -> Option<Prompt> {
        let s = &self.sessions[i];
        let failed = s.work.active.iter().find(|p| p.id == request)?;
        if failed.automated
            || failed.resumed
            || failed.flow.is_some()
            || failed.outgoing.target.many()
            || s.items.iter().any(|item| {
                item.id == request && matches!(&item.body,Body::Text{to:Some(t),..} if t.many())
            })
            || !failed.outgoing.files.is_empty()
            || failed.outgoing.text.starts_with('/')
            || s.merge.is_some()
            || s.items.iter().any(|item| {
                item.author == a.author()
                    && item.turn == s.run[a.i()].turn_no
                    && matches!(
                        item.body,
                        Body::Tool { .. } | Body::Text { .. } | Body::Artifact { .. }
                    )
            })
        {
            return None;
        }
        let to = if failure_kind(error)? {
            let to = s.cfg.fallback?;
            if to == a
                || self.missing(to)
                || !self.account[to.i()].error.is_empty()
                || !self.team().contains(&to)
                || !self.has_model(to)
                || !available(&self.limits[to.i()], util::now())
            {
                return None;
            }
            to
        } else if s.cfg.recovery {
            a
        } else {
            return None;
        };
        let mut p = failed.clone();
        p.automated = true;
        p.outgoing.target = to.target();
        p.mode = Some(Flow::Parallel);
        Some(p)
    }

    pub fn schedule(&mut self, i: usize, job: Schedule) -> bool {
        let s = &mut self.sessions[i];
        if job.text.trim().is_empty()
            || job.text.trim_start().starts_with('/')
            || s.work.schedules.len() >= 32
            || util::design_preview()
        {
            return false;
        }
        s.work.schedules.push(job);
        if self.persist_work(i) {
            true
        } else {
            self.sessions[i].work.schedules.pop();
            false
        }
    }
    pub fn cancel_schedule(&mut self, i: usize, index: usize) {
        let job = self.sessions[i].work.schedules.remove(index);
        if !self.persist_work(i) {
            self.sessions[i].work.schedules.insert(index, job)
        }
    }

    pub(super) fn run_due(&mut self, i: usize, now: i64) {
        let s = &self.sessions[i];
        if s.archived
            || s.loading
            || s.any_busy()
            || !s.work.queue.is_empty()
            || !s.work.interrupted.is_empty()
            || util::design_preview()
        {
            return;
        }
        let Some(n) = s.work.schedules.iter().position(|j| j.next <= now) else {
            return;
        };
        let job = s.work.schedules[n].clone();
        if !self.team().contains(&job.agent) || !available(&self.limits[job.agent.i()], now) {
            return;
        }
        let id = s.id.clone();
        if !s.loaded {
            self.request_chat(&id);
            return;
        }
        let s = &mut self.sessions[i];
        let cfg = s.cfg.of(job.agent);
        if cfg.perm != job.perm
            || cfg.model != job.model
            || job.talk != s.cfg.talk
            || job.cwd != s.cwd
        {
            s.notice(
                Author::System,
                "Scheduled prompt cancelled because the project, model or permissions changed.",
                true,
            );
            self.cancel_schedule(i, n);
            return;
        }
        let mut p = Prompt::new(Outgoing {
            text: job.text.clone(),
            files: vec![],
            target: job.agent.target(),
        });
        p.mode = Some(Flow::Parallel);
        p.automated = true;
        s.work.queue.push_back(p);
        if job.interval == 0 {
            s.work.schedules.remove(n);
        } else {
            s.work.schedules[n].next = now.saturating_add(job.interval.max(60));
        }
        if !self.persist_work(i) {
            let work = &mut self.sessions[i].work;
            work.queue.pop_back();
            if job.interval == 0 {
                work.schedules.insert(n, job)
            } else {
                work.schedules[n] = job
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedules_persist_and_coalesce_overdue_triggers() {
        let (mut e, _, _) = super::super::tests::engine();
        let s = &e.sessions[0];
        let job = Schedule {
            next: 100,
            interval: 120,
            agent: Agent::Claude,
            text: "status".into(),
            model: s.cfg.claude.model.clone(),
            perm: s.cfg.claude.perm.clone(),
            cwd: s.cwd.clone(),
            talk: false,
        };
        assert!(e.schedule(0, job));
        e.run_due(0, 1000);
        e.run_due(0, 1001);
        let state = e.store.sessions().unwrap().remove(0).work.unwrap();
        assert_eq!(state.queue.len(), 1);
        assert!(state.queue[0].automated);
        assert_eq!(state.schedules[0].next, 1120);
        e.cancel_schedule(0, 0);
        assert!(
            e.store
                .sessions()
                .unwrap()
                .remove(0)
                .work
                .unwrap()
                .schedules
                .is_empty()
        );
    }
    #[test]
    fn no_recovery_by_default_or_after_an_attempt() {
        let (mut e, _, _) = super::super::tests::engine();
        let p = Prompt::new(Outgoing {
            text: "hello".into(),
            files: vec![],
            target: Agent::Claude.target(),
        });
        let id = p.id.clone();
        e.sessions[0].work.active.push(p);
        assert!(
            e.recovery_prompt(0, Agent::Claude, &id, "network error")
                .is_none()
        );
        e.sessions[0].cfg.recovery = true;
        let retry = e
            .recovery_prompt(0, Agent::Claude, &id, "network error")
            .unwrap();
        e.sessions[0].work.active[0] = retry;
        assert!(
            e.recovery_prompt(0, Agent::Claude, &id, "network error")
                .is_none()
        );
    }
    #[test]
    fn routing_respects_limits_and_specialties() {
        assert!(
            match_score("Fix a crash", "debug tests") > match_score("Fix a crash", "design layout")
        );
        let mut limit = LimitWindow {
            used: 100.,
            resets: 12,
            ..Default::default()
        };
        assert!(!available(&[limit.clone()], 11));
        limit.resets = 10;
        assert!(available(&[limit], 11));
        assert_eq!(failure_kind("usage limit"), Some(true));
        assert_eq!(failure_kind("network error"), Some(false));
        assert_eq!(failure_kind("approval denied"), None);
    }
}
