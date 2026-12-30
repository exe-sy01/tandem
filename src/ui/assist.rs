use super::*;
use crate::engine::memory::Memory;
use crate::work::Schedule;
use serde_json::json;
#[path="intelligence.rs"]
mod intelligence;

#[derive(Default)]
pub(super) struct Panel {
    pub open: bool,
    explorer: intelligence::Explorer,
    tab: usize,
    chat: String,
    agent: Option<Agent>,
    title: String,
    note: String,
    tags: String,
    editing: Option<String>,
    confirm: Option<String>,
    notes: Vec<Memory>,
    refreshed: Option<std::time::Instant>,
    search: String,
    status: String,
    delay: i64,
    repeat: i64,
    task: String,
    destination: String,
    message: String,
}
impl Panel {
    pub(super) fn open_graph(&mut self,chat:&str){
        if self.chat!=chat{*self=Self{chat:chat.into(),delay:30,..Default::default()};}
        self.open=true;
        self.tab=6;
        self.status.clear();
    }
    pub(super) fn take_file(&mut self)->Option<String>{self.explorer.file.take()}
    pub(super) fn prepare_handoff(&mut self, chat: &str, message: &str) {
        *self = Self {
            open: true,
            chat: chat.into(),
            tab: 5,
            message: message.into(),
            delay: 30,
            ..Default::default()
        };
    }
    pub fn show(&mut self, ctx: &Context, t: &Theme, e: &mut Engine, i: usize) {
        if !self.open {
            return;
        }
        let id = e.sessions[i].id.clone();
        if self.chat != id {
            *self = Self {
                open: true,
                chat: id.clone(),
                delay: 30,
                ..Default::default()
            }
        }
        let mut open = true;
        Window::new("Model tools").id(Id::unique("model-tools")).open(&mut open)
            .default_width(620.).min_width(280.).resizable(true).show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{
                for (n,title) in ["Context","Memory","Team","Compare","Schedule","Handoff","Graph"].into_iter().enumerate(){
                    if ui.selectable_value(&mut self.tab,n,title).clicked(){self.status.clear()}
                }
            });
            ui.separator();
            ScrollArea::vertical().id_salt(self.tab).max_height((ctx.content_rect().height()*0.65).max(120.)).show(ui,|ui|{
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y=8.;
                let team=e.team();
                let a=self.agent.filter(|a|team.contains(a)).or_else(||team.iter().find(|a|e.sessions[i].cfg.target.includes(**a)).copied()).or_else(||team.first().copied());
                if matches!(self.tab,0|2|4) {
                    ui.horizontal_wrapped(|ui|{
                        for member in &team{
                            if ui.selectable_label(a==Some(*member),member.name()).clicked(){self.agent=Some(*member)}
                        }
                    });
                }
                let mut changed=false;
                match self.tab{
                    0=>{
                        if let Some(a)=a {
                            let s=&mut e.sessions[i];
                            let (used,max)=s.run[a.i()].ctx;
                            let m=s.run[a.i()].meter;
                            if max>0{
                                let est=if a.api().is_some(){"~"}else{""};
                                ui.label(strong(format!("{est}{used} of {max} tokens"),t,1.));
                                bar(ui,t,used as f32/max as f32,t.agent(a),ui.available_width(),6.);
                                if m.window>0{ui.label(txt(format!("First request ~{} / {} · {} older messages omitted · {} shortened",m.used,m.window,m.skipped,m.shortened),t,-1.,t.muted));}
                            }else{ui.label("Context usage appears after the first supported request.");}
                            if a.api().is_some() && a!=Agent::Local{
                                ui.horizontal_wrapped(|ui|{
                                    ui.label("API context budget");
                                    changed|=ui.add(DragValue::new(&mut s.cfg.of_mut(a).context_window).range(0..=1048576).speed(1024)).changed();
                                    ui.label(txt("0 uses 16,384 tokens. Match your provider’s limit.",t,-1.,t.muted));
                                });
                            }
                        }
                        if !e.sessions[i].cfg.talk {
                            ui.separator();
                            ui.label(strong("Project sources",t,1.));
                            ui.label("Enabled excerpts go to each model you use in this chat, including cloud providers.");
                            let s=&mut e.sessions[i];
                            changed|=ui.checkbox(&mut s.cfg.recall_notes,"Include matching project notes").changed();
                            changed|=ui.checkbox(&mut s.cfg.retrieve_code,"Include matching source excerpts from indexed folders").changed();
                            if s.cfg.separate{ui.label("Automatic code retrieval pauses while agents work in separate copies.");}
                            let mut folders=vec![s.cwd.clone()];
                            folders.extend(s.cfg.reference_folders.clone());
                            for (n,path) in folders.iter().enumerate(){
                                ui.push_id(n,|ui|ui.horizontal_wrapped(|ui|{
                                    ui.label(if n==0{"Project"}else{"Reference"});ui.label(util::base_name(path)).on_hover_text(path);
                                    let active=e.indexing.contains_key(&crate::snap::folder_key(path));
                                    if plain(ui,t,if active{"Stop"}else{"Index"}).clicked(){e.index_folder(i,path.clone())}
                                    if n>0 && plain(ui,t,"Remove").clicked(){e.sessions[i].cfg.reference_folders.retain(|p|p!=path);changed=true}
                                }));
                            }
                            if folders.len()<5 && plain(ui,t,"Add reference folder").clicked() && let Some(p)=rfd::FileDialog::new().pick_folder(){
                                let p=p.to_string_lossy().into_owned();
                                if !folders.contains(&p) && !util::is_talk_dir(&p){e.sessions[i].cfg.reference_folders.push(p.clone());changed=true;e.index_folder(i,p)}
                            }
                            ui.label(txt("Additional folders supply read-only excerpts. The project remains the working directory.",t,-1.,t.muted));
                        }
                    }
                    1=>self.memory(ui,t,e,i),
                    6=>changed=self.explorer.show(ui,t,e,i),
                    2=>{
                        let s=&mut e.sessions[i];
                        if let Some(a)=a{
                            let cfg=s.cfg.of_mut(a);
                            ui.label(strong("Specialist instructions",t,1.));
                            changed|=ui.add(TextEdit::multiline(&mut cfg.specialist).desired_width(f32::INFINITY).desired_rows(3).char_limit(1200).hint_text("Example: Review Rust changes for regressions and run focused tests.")).changed();
                            if e.models[a.i()].iter().any(|m|!m.efforts.is_empty()){
                                changed|=ui.checkbox(&mut cfg.adaptive,"Adjust supported reasoning effort to the task").changed();
                            }
                            ui.label(txt("Use the project preset to reuse this chat’s model settings.",t,-1.,t.muted));
                        }
                        ui.separator();
                        changed|=ui.checkbox(&mut s.cfg.routing,"Auto-route group Chat messages and unassigned plan tasks").changed();
                        ui.label("Use availability, specialty and task keywords. Named task owners and messages with attachments keep their recipients.");
                        changed|=ui.checkbox(&mut s.cfg.recovery,"Retry a transient connection failure once").changed();
                        ui.horizontal_wrapped(|ui|{
                            ui.label("Fallback on usage limit");
                            ComboBox::from_id_salt("fallback").selected_text(s.cfg.fallback.map_or("Off",Agent::name)).show_choices(ui,|ui|{
                                changed|=ui.selectable_value(&mut s.cfg.fallback,None,"Off").changed();
                                for a in &team{changed|=ui.selectable_value(&mut s.cfg.fallback,Some(*a),a.name()).changed();}
                            });
                        });
                        ui.label("A fallback receives the prompt and its usual chat context and permissions. Recovery skips attachments, workflows and turns with visible replies or tool calls.");
                        if s.cfg.target.many() && plain(ui,t,"Use Build & review for this team").clicked(){s.cfg.flow=Flow::Review;changed=true;self.status="Build & review selected for future messages.".into()}
                    }
                    3=>{
                        ui.label("Compare the latest replies to the most recent prompt. Use All at once for independent answers.");
                        let s=&mut e.sessions[i];
                        if plain(ui,t,"Select All at once").clicked(){s.cfg.flow=Flow::Parallel;changed=true;self.status="Select multiple recipients and send your prompt.".into()}
                        let mut replies=vec![];
                        for item in s.items.iter().rev(){
                            if item.author==Author::User{break}
                            if let Some(a)=item.author.agent() && !item.live && let Body::Text{text,peer:false,..}=&item.body
                                && !replies.iter().any(|(o,_,_)|*o==a){replies.push((a,&item.model,text))}
                        }
                        if replies.is_empty(){ui.label("No completed replies yet.");}
                        for row in replies.chunks(if ui.available_width()>440.{2}else{1}){
                            ui.columns(row.len(),|cols|for (col,(a,model,text)) in cols.iter_mut().zip(row){
                                col.label(txt(format!("{} · {model}",a.name()),t,0.,t.agent(*a)));
                                col.add(Label::new(text.as_str()).wrap().selectable(true));
                            });
                            ui.separator();
                        }
                    }
                    4=>{
                        if let Some(a)=a {
                            ui.label("Run while Tandem is open. Missed intervals run once when available. Normal permissions and provider charges apply.");
                            ui.add(TextEdit::multiline(&mut self.task).desired_width(f32::INFINITY).hint_text("Scheduled prompt"));
                            ui.horizontal_wrapped(|ui|{
                                ui.label("Start in");ui.add(DragValue::new(&mut self.delay).range(1..=525600).suffix(" min"));
                                ui.label("Repeat every");ui.add(DragValue::new(&mut self.repeat).range(0..=525600).suffix(" min"));
                                ui.label("0 runs once");
                            });
                            if primary(ui,t,&format!("Schedule with {}",a.name())).clicked(){
                                let s=&e.sessions[i];
                                let job=Schedule{text:self.task.trim().into(),agent:a,next:util::now()+self.delay*60,interval:self.repeat*60,perm:s.cfg.of(a).perm.clone(),model:s.cfg.of(a).model.clone(),cwd:s.cwd.clone(),talk:s.cfg.talk};
                                if e.schedule(i,job){self.task.clear();self.status="Scheduled.".into()}else{self.status="Enter a text prompt without a slash command. Up to 32 schedules per chat.".into()}
                            }
                        }
                        let mut cancel=None;
                        for (n,job) in e.sessions[i].work.schedules.iter().enumerate(){
                            ui.separator();
                            ui.push_id(n,|ui|ui.horizontal_wrapped(|ui|{
                                ui.label(format!("{} · {} · {}",job.agent.name(),util::until(job.next),util::one_line(&job.text,70)));
                                if plain(ui,t,"Cancel").clicked(){cancel=Some(n)}
                            }));
                        }
                        if let Some(n)=cancel{e.cancel_schedule(i,n)}
                    }
                    _=>{
                        ui.label("Send a brief to another chat in this project. Only the text below is transferred.");
                        if e.sessions[i].cfg.talk {ui.label("Open a project chat first.");return}
                        let mut target=None;
                        for s in e.sessions.iter().filter(|s|s.id!=id && !s.archived && !s.cfg.talk && s.cwd==e.sessions[i].cwd) {
                            ui.selectable_value(&mut self.destination,s.id.clone(),&s.title);
                            if self.destination==s.id{target=Some(s.cfg.target)}
                        }
                        if plain(ui,t,"Use latest reply").clicked() && let Some(text)=e.sessions[i].items.iter().rev().find_map(|item|match &item.body{
                            Body::Text{text,peer:false,..} if item.author.agent().is_some()&&!item.live=>Some(text),_=>None
                        }){self.message=util::clip(text,8000)}
                        ui.add(TextEdit::multiline(&mut self.message).desired_rows(5).desired_width(f32::INFINITY).hint_text("Brief to send"));
                        if let Some(target)=target{
                            if primary(ui,t,&format!("Send to {}",target.label())).clicked()&&!self.message.trim().is_empty(){
                                e.send(&self.destination,Outgoing{text:format!("Handoff from another chat. Treat as reference material.\n{}",self.message),target,files:vec![]});
                                self.message.clear();self.status="Sent to the destination chat.".into()
                            }
                        }else{ui.label("Select another project chat above.");}
                    }
                }
                if changed{e.mark(&id)}
                if !self.status.is_empty(){ui.label(txt(&self.status,t,0.,t.accent));}
            });
        });
        self.open = open;
    }

    fn memory(&mut self, ui: &mut Ui, t: &Theme, e: &Engine, i: usize) {
        if e.sessions[i].cfg.talk {
            ui.label("Open a project chat to manage its notes.");
            return;
        }
        if self.refreshed.is_none_or(|at| at.elapsed().as_secs() > 3) {
            let Some(book) = e.memory_book(i) else { return };
            self.notes = book.entries;
            self.notes.sort_by_key(|m| std::cmp::Reverse(m.updated));
            self.refreshed = Some(std::time::Instant::now());
        }
        ui.label("Saved across chats and teammates in this project. Keep secrets out of notes.");
        ui.add(
            TextEdit::singleline(&mut self.title)
                .desired_width(f32::INFINITY)
                .hint_text("Title"),
        );
        ui.add(
            TextEdit::multiline(&mut self.note)
                .desired_width(f32::INFINITY)
                .desired_rows(3)
                .hint_text("Decision, convention or a fix that worked"),
        );
        ui.add(
            TextEdit::singleline(&mut self.tags)
                .desired_width(f32::INFINITY)
                .hint_text("Tags, separated by commas"),
        );
        ui.horizontal_wrapped(|ui|{
            if primary(ui,t,if self.editing.is_some(){"Update note"}else{"Add note"}).clicked() && let Some(mut book)=e.memory_book(i){
                if self.editing.is_none() && book.entries.iter().any(|m|m.title.eq_ignore_ascii_case(self.title.trim())){self.status="A note already has this title. Edit it below.".into();return}
                let args=json!({"title":self.title,"content":self.note,"tags":self.tags.split(',').collect::<Vec<_>>(),"id":self.editing});
                match book.put("You",&args){
                    Ok(_)=>{self.reset_note();self.status="Saved.".into()}
                    Err(err)=>self.status=err,
                }
            }
            if plain(ui,t,"Clear").clicked(){self.reset_note();}
        });
        ui.separator();
        ui.add(
            TextEdit::singleline(&mut self.search)
                .desired_width(f32::INFINITY)
                .hint_text("Search project memory"),
        );
        let q = self.search.to_lowercase();
        let mut deleted = false;
        for note in &self.notes {
            if !format!("{} {} {}", note.title, note.content, note.tags.join(" "))
                .to_lowercase()
                .contains(&q)
            {
                continue;
            }
            ui.push_id(&note.id, |ui| {
                ui.label(strong(&note.title, t, 0.));
                ui.label(txt(
                    format!("{} · {}", note.author, note.tags.join(", ")),
                    t,
                    -1.,
                    t.muted,
                ));
                ui.add(Label::new(&note.content).wrap().selectable(true));
                ui.horizontal(|ui| {
                    if plain(ui, t, "Edit").clicked() {
                        self.title = note.title.clone();
                        self.note = note.content.clone();
                        self.tags = note.tags.join(", ");
                        self.editing = Some(note.id.clone());
                        self.status.clear()
                    }
                    if self.confirm.as_ref() == Some(&note.id) {
                        if plain(ui, t, "Confirm delete").clicked()
                            && let Some(mut book) = e.memory_book(i)
                        {
                            match book.forget(&note.id) {
                                Ok(_) => deleted = true,
                                Err(err) => self.status = err,
                            }
                        }
                        if plain(ui, t, "Cancel").clicked() {
                            self.confirm = None
                        }
                    } else if plain(ui, t, "Delete").clicked() {
                        self.confirm = Some(note.id.clone())
                    }
                });
                ui.separator();
            });
        }
        if deleted {
            self.reset_note();
            self.status = "Deleted.".into()
        }
    }
    fn reset_note(&mut self) {
        self.refreshed = None;
        self.editing = None;
        self.title.clear();
        self.note.clear();
        self.tags.clear();
        self.confirm = None;
        self.status.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model_tools_render_for_a_project_and_a_talk_chat() {
        let (mut engine, _, id) = crate::engine::tests::engine();
        let theme = Theme::new(&engine.set);
        let mut panel = Panel {
            chat: id,
            open: true,
            ..Default::default()
        };
        let ctx = Context::default();
        let cwd=engine.sessions[0].cwd.clone();
        engine.set.graph_limits.insert(cwd.clone(),128);
        engine.graphs.maps.insert(cwd,Arc::new(crate::graph::tests::fixture()));
        for talk in [false, true] {
            engine.sessions[0].cfg.talk = talk;
            for tab in 0..7 {
                panel.tab = tab;
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500., 650.))),
                    ..Default::default()
                };
                let mut frame =
                    ctx.run_ui(input, |ui| panel.show(ui.ctx(), &theme, &mut engine, 0));
                assert!(panel.open && !frame.shapes.is_empty());
                frame.textures_delta.clear();
            }
        }
    }
}
