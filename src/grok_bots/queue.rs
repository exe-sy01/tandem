//! Only autonomous assignments that have never reached the network can be queued.
use super::*;
use std::time::Instant;

#[derive(Debug)]
pub(super) struct BridgePending;
impl std::fmt::Display for BridgePending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "Bridge connecting. Your draft is safe. Check Settings → Connections before sending.",
        )
    }
}
impl std::error::Error for BridgePending {}

impl Engine {
    pub(super) fn enqueue_bot(&mut self, chat: &str, id: &str) -> Result<()> {
        let changed=self.store.db.execute("UPDATE bot_jobs SET state='Queued',updated=?1,expires=?1+600 WHERE id=?2 AND session=?3 AND state='Draft' AND EXISTS(SELECT 1 FROM bot_delegations WHERE job=?2 AND started IS NOT NULL)",params![util::now(),id,chat])?;
        ensure!(changed == 1, "Cannot queue this task");
        self.bot_listener.next_queue_check = Some(Instant::now());
        Ok(())
    }
    pub(crate) fn hold_queued_bot(&self, id: &str, reason: &str) -> Result<()> {
        let tx = self.store.db.unchecked_transaction()?;
        if tx.execute("UPDATE bot_jobs SET state='Draft',expires=0,updated=?,result=? WHERE id=? AND state='Queued'",params![util::now(),reason,id])?==1{
        tx.execute("UPDATE bot_delegations SET started=NULL WHERE job=?",[id])?;
    }
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn pause_bot_queue(&mut self, chat: &str, agent: Option<Agent>) {
        let result = (|| -> Result<()> {
            let mut q=self.store.db.prepare("SELECT id FROM bot_jobs WHERE session=?1 AND state='Queued' AND (?2 IS NULL OR sender=?2)")?;
            let ids = q
                .query_map(params![chat, agent.map(Agent::name)], |r| {
                    r.get::<_, String>(0)
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for id in ids {
                self.hold_queued_bot(&id, "Stopped before sending.")?
            }
            Ok(())
        })();
        if let Err(e) = result {
            self.toast(e.to_string(), true)
        }
    }
    pub(crate) fn poll_bot_queue(&mut self) {
        if !self
            .bot_listener
            .next_queue_check
            .is_some_and(|due| Instant::now() >= due)
        {
            return;
        }
        let online = self.bot_listener.bridge.state().url.is_some();
        match self.drain_bot_queue(online, Engine::dispatch_bot) {
            Ok(false) => self.bot_listener.next_queue_check = None,
            Ok(true) => {
                self.bot_listener.next_queue_check = Some(Instant::now() + Duration::from_secs(1))
            }
            Err(err) => {
                self.bot_listener.next_queue_check = Some(Instant::now() + Duration::from_secs(15));
                self.toast(err.to_string(), true)
            }
        }
    }
    pub(super) fn drain_bot_queue(
        &mut self,
        online: bool,
        send: fn(&mut Engine, &str, &str) -> Result<()>,
    ) -> Result<bool> {
        let waiting = {
            let mut q=self.store.db.prepare("SELECT j.id,j.session,j.sender,j.name,j.expires,d.request,d.depth,j.route FROM bot_jobs j JOIN bot_delegations d ON d.job=j.id WHERE j.state='Queued' ORDER BY j.rowid")?;
            q.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, u32>(6)?,
                    r.get::<_, String>(7)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut pending = false;
        let policy = self.set.bot_policy.clone();
        for (id, chat, sender, name, deadline, request, depth, route) in waiting {
            let allowed = self.set.peer_tools
                && self.set.bot_tunnel
                && policy.mode == Mode::Autonomous
                && self.idx(&chat).is_some_and(|i| !self.sessions[i].archived)
                && Agent::named(&sender).is_some_and(|a| {
                    !self.set.off.contains(&a)
                        && (!a.connection() || self.set.enabled_connections.contains(&a))
                });
            let reason = if !allowed {
                Some("Automatic delegation disabled.")
            } else if util::now() >= deadline {
                Some("Bridge unavailable for 10 minutes.")
            } else if !online {
                pending = true;
                continue;
            } else if !self.queue_limits_ok(&chat, &request, &route, depth)? {
                Some("Delegation limits changed.")
            } else {
                None
            };
            if let Some(reason) = reason {
                self.hold_queued_bot(&id, reason)?;
                self.toast(format!("{name} · {reason} Saved as draft."), false);
                continue;
            }
            // start_job atomically claims the row before starting HTTP. Never retry an ambiguous send.
            match send(self, &chat, &id) {
                Ok(()) => {
                    self.store.db.execute(
                        "UPDATE bot_delegations SET started=? WHERE job=?",
                        params![util::now(), id],
                    )?;
                    self.toast(format!("{sender} → {name} · Sending queued task"), false);
                }
                Err(err) if err.is::<BridgePending>() => pending = true,
                Err(err) => {
                    self.hold_queued_bot(&id, &err.to_string())?;
                    self.toast(format!("{name} · {err}"), true)
                }
            }
        }
        Ok(pending)
    }
}
