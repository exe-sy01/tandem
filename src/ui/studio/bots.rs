use super::*;
use crate::grok_bots::{Job, Route, SETUP};
#[derive(Default)]
pub(super) struct Panel {
    name: String,
    role: String,
    url: String,
    key: String,
    callback: String,
    adding: bool,
    editing_role: Option<(String, String)>,
    selected: String,
    task: String,
    remove: String,
    manual: String,
    result: String,
}
fn field(ui: &mut Ui, text: &mut String, hint: &str, mask: bool) {
    ui.add(
        TextEdit::singleline(text)
            .password(mask)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    );
}
impl Panel {
    pub fn show(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, i: usize) {
        if let Err(err) = self.content(ui, t, e, i) {
            e.toast(err.to_string(), true)
        }
    }
    fn content(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, i: usize) -> anyhow::Result<()> {
        let chat = e.sessions[i].id.clone();
        let bots = e.store.routes()?;
        if e.set.peer_tools
            && e.set.bot_policy.mode == crate::grok_bots::Mode::Autonomous
            && let Some(summary) = e.delegation_usage(i)
        {
            hint(ui, t, summary);
        }
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(30., 30.), Sense::hover());
            super::super::marks::paint(ui, Agent::Grok, rect.center(), 26., t.grok);
            heading(ui, t, "Grok Bots");
            if !bots.is_empty()
                && plain(ui, t, if self.adding { "Cancel" } else { "+ Add bot" }).clicked()
            {
                self.adding = !self.adding;
                self.key.clear();
                self.url.clear()
            }
        });
        hint(
            ui,
            t,
            "Cloud specialists across your workspace   ·   Tasks stay with this chat",
        );
        if let Some(err) = &e.bot_listener.error {
            ui.colored_label(t.bad, format!("Reports unavailable · {err}"));
            if ui.button("Retry listener").clicked() {
                e.bot_listener.start(&e.tx)?
            }
        }
        ui.add_space(8.);
        if bots.is_empty() || self.adding {
            Frame::new().inner_margin(12).corner_radius(t.r_small()).fill(t.raised).show(ui,|ui|->anyhow::Result<()>{
 ui.set_width(ui.available_width());
 ui.label(strong("Connect a routine",t,2.));
 hint(ui,t,"1   Open the individual bot in Grok Bot. Paste the setup request to create its own webhook.");
 ui.horizontal_wrapped(|ui|{
 if plain(ui,t,"Copy setup request").clicked(){ui.ctx().copy_text(SETUP.into());e.toast("Setup request copied",false)}
 ui.hyperlink_to("Routine guide ↗","https://docs.grok.com/grok-bot/routine-triggers");
 });
 ui.collapsing("Read setup request",|ui|{ui.label(SETUP);});
 ui.add_space(8.);
 hint(ui,t,"2   Copy the URL and key from that routine. Use a different routine for each bot.");
 field(ui,&mut self.name,"Bot name, e.g. Atlas",false);
 field(ui,&mut self.role,"Speciality or assignment (optional)",false);
 field(ui,&mut self.url,"HTTPS webhook URL",true);
 field(ui,&mut self.key,"Webhook key or Authorization header",true);
 hint(ui,t,if cfg!(windows) {"Saved in Windows Credential Manager. Leave the callback blank to follow Settings → Connections."} else {"Saved in your Secret Service keyring. Leave the callback blank to follow Settings → Connections."});
 ui.collapsing("Custom callback  ·  overrides Settings → Connections",|ui|{
 ui.label("Forward only POST /tandem/grok-report from an HTTPS address you control to 127.0.0.1:47863. Keep Tandem open. Each job accepts reports for 24 hours or until closed.");
 field(ui,&mut self.callback,"https://your-host/tandem/grok-report",false);
 });
 if !self.callback.is_empty(){hint(ui,t,format!("Reports via {}",self.callback))}
 if primary(ui,t,"Save bot").clicked(){
 anyhow::ensure!(!util::design_preview(),"Preview only");
 let id=e.store.add_bot(&self.name,&self.role,&self.url,&self.key,&self.callback)?;
 e.sync_bot_bridge();
 *self=Self{selected:id,task:std::mem::take(&mut self.task),..Default::default()};
 }
 Ok(())
 }).inner?;
        } else {
            if !bots.iter().any(|b| b.id == self.selected) {
                self.selected = bots[0].id.clone()
            }
            ui.horizontal_wrapped(|ui| {
                for bot in &bots {
                    if ui
                        .selectable_label(self.selected == bot.id, &bot.name)
                        .clicked()
                    {
                        self.selected = bot.id.clone();
                        self.remove.clear()
                    }
                }
            });
            if let Some(b) = bots.iter().find(|b| b.id == self.selected) {
                self.compose(ui, t, e, &chat, b)?;
            }
        }
        ui.add_space(12.);
        ui.separator();
        let jobs = e.store.jobs(&chat, None)?;
        ui.label(strong("Task history", t, 2.));
        if jobs.is_empty() {
            hint(
                ui,
                t,
                "Approved tasks and agent proposals will appear here.",
            )
        }
        for j in &jobs {
            ui.push_id(&j.id, |ui| self.job(ui, t, e, &chat, j)).inner?;
        }
        Ok(())
    }
    fn compose(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        e: &mut Engine,
        chat: &str,
        b: &Route,
    ) -> anyhow::Result<()> {
        ui.horizontal_wrapped(|ui| {
            let mode = if e.set.peer_tools {
                e.set.bot_policy.mode
            } else {
                crate::grok_bots::Mode::Manual
            };
            hint(ui, t, format!("{mode:?} · Settings → Teamwork"));
            if plain(ui, t, "Edit speciality").clicked() {
                self.editing_role = Some((b.id.clone(), b.role.clone()))
            }
        });
        if let Some((id, role)) = &mut self.editing_role
            && id == &b.id
        {
            field(
                ui,
                role,
                "Leave blank for balanced generalist routing",
                false,
            );
            if plain(ui, t, "Save speciality").clicked() {
                anyhow::ensure!(role.len() <= 400, "Use a shorter speciality");
                e.store.db.execute(
                    "UPDATE bot_routes SET role=? WHERE id=?",
                    rusqlite::params![role.trim(), b.id],
                )?;
                self.editing_role = None;
            } else if plain(ui, t, "Cancel").clicked() {
                self.editing_role = None
            }
        } else if b.role.is_empty() {
            hint(ui, t, "Generalist · Balanced workload");
        } else {
            ui.label(&b.role);
        }
        if b.callback.is_empty() && e.set.bot_tunnel {
            let state = e.bot_listener.bridge.state();
            ui.colored_label(
                if state.url.is_some() { t.good } else { t.muted },
                format!("Cloudflare  ·  {}", state.message),
            );
            if state.generation > 1 {
                hint(
                    ui,
                    t,
                    "Tunnel restarted. Earlier jobs may only report in Grok Bot.",
                )
            }
        } else if b.callback.is_empty() {
            hint(
                ui,
                t,
                "Manual results  ·  Read replies in Grok Bot or paste them here.",
            )
        } else {
            hint(ui, t, format!("Reports via {}", b.callback))
        }
        ui.add(
            TextEdit::multiline(&mut self.task)
                .hint_text("Assign a task to this bot…")
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        hint(
            ui,
            t,
            "Sends task and job metadata. Reports can include files. Each dispatch may consume plan usage.",
        );
        let mut send = false;
        let mut remove = false;
        ui.horizontal_wrapped(|ui| {
            send = primary(ui, t, &format!("Send to {}", b.name)).clicked();
            if self.remove == b.id {
                remove = danger(ui, t, "Disconnect across all chats").clicked();
                if plain(ui, t, "Keep bot").clicked() {
                    self.remove.clear()
                }
            } else if plain(ui, t, "Disconnect").clicked() {
                self.remove = b.id.clone()
            }
        });
        if self.remove == b.id {
            hint(
                ui,
                t,
                "Disconnecting closes local tracking in every chat. Remote work continues.",
            )
        }
        if remove {
            e.store.forget_bot(&b.id)?;
            e.sync_bot_bridge();
            self.remove.clear()
        }
        if send {
            e.flush(false);
            let id = e.store.propose(chat, &b.id, "You", &self.task)?;
            self.task.clear();
            e.dispatch_bot(chat, &id)?;
        }
        Ok(())
    }
    fn job(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        e: &mut Engine,
        chat: &str,
        j: &Job,
    ) -> anyhow::Result<()> {
        let pending = j.state == "Draft";
        let color = match j.state.as_str() {
            "Unknown" | "Rejected" | "Failed" => t.bad,
            "Done" | "Manual result" => t.good,
            "Draft" => t.warn,
            _ => t.accent,
        };
        Frame::new()
            .inner_margin(12)
            .fill(t.raised)
            .corner_radius(t.r_small())
            .show(ui, |ui| -> anyhow::Result<()> {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(strong(&j.name, t, 1.));
                    ui.label(txt(&j.state, t, 0., color));
                    hint(
                        ui,
                        t,
                        format!("from {}   ·   {}", j.sender, util::ago(j.updated)),
                    );
                });
                if j.state=="Queued"{
                    hint(ui,t,"Waiting for the bridge · Sends automatically within 10 minutes. After that it becomes a draft.");
                    if plain(ui,t,"Cancel automatic send").clicked(){e.hold_queued_bot(&j.id,"Automatic send cancelled.")?;}
                }
                if pending {
                    ui.label(&j.task);
                } else {
                    ui.collapsing(util::one_line(&j.task, 82), |ui| {
                        ui.label(&j.task);
                        hint(ui, t, &j.id);
                    });
                }
                if !j.result.is_empty() {
                    ui.label(&j.result);
                    if plain(ui, t, "Copy report").clicked() {
                        ui.ctx().copy_text(j.result.clone())
                    }
                }
                if j.state == "Received" {
                    hint(
                        ui,
                        t,
                        "Webhook received. Waiting for the bot to report or for a manual result.",
                    )
                }
                if pending {
                    hint(
                        ui,
                        t,
                        "Review before sharing. Final reports return to the requesting agent and can resume its work. Plan usage applies.",
                    );
                    if primary(ui, t, &format!("Approve and send to {}", j.name)).clicked() {
                        e.dispatch_bot(chat, &j.id)?
                    }
                }
                if matches!(j.state.as_str(), "Received" | "Unknown" | "Working")
                    && self.manual != j.id
                    && plain(ui, t, "Paste result").clicked()
                {
                    self.manual = j.id.clone();
                    self.result.clear()
                }
                if self.manual == j.id {
                    ui.add(
                        TextEdit::multiline(&mut self.result)
                            .desired_width(f32::INFINITY)
                            .char_limit(12000),
                    );
                    if plain(ui, t, "Save result").clicked() && !self.result.trim().is_empty() {
                        e.store.close_job(chat, &j.id, &self.result)?;
                        self.manual.clear()
                    }
                }
                if matches!(
                    j.state.as_str(),
                    "Received" | "Unknown" | "Working" | "Draft"
                ) && plain(
                    ui,
                    t,
                    if pending {
                        "Dismiss"
                    } else {
                        "Close tracking only"
                    },
                )
                .on_hover_text("Remote work continues. Stop work in Grok Bot.")
                .clicked()
                {
                    e.store.close_job(chat, &j.id, "")?;
                    self.manual.clear()
                }
                Ok(())
            })
            .inner
    }
}
