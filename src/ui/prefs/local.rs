use super::*;
use crate::local::{
    self, Model,
    install::{self, Cancel, Package, Progress},
    size,
};
use std::{
    sync::{atomic::Ordering, mpsc},
    time::Duration,
};
const LOCAL: Agent = Agent::Local;

enum Outcome {
    Benchmark(String),
    Done(&'static str),
    Packages(Vec<Package>),
    Model(Model),
}
struct Job {
    status: Progress,
    cancel: Cancel,
    rx: mpsc::Receiver<Result<Outcome, String>>,
}
#[derive(Default)]
pub struct Page {
    results:Vec<String>,
    last_sample:Option<std::time::Instant>,
    sample:Option<local::performance::Sample>,
    pending:Option<mpsc::Receiver<local::performance::Sample>>,
    repo: String,
    files: Vec<Package>,
    job: Option<Job>,
    error: String,
    hardware: Option<Arc<Mutex<String>>>,
}
impl Page {
    fn start<F>(&mut self, ui: &Ui, label: &str, work: impl FnOnce(Progress, Cancel) -> F + Send + 'static)
    where
        F: std::future::Future<Output = anyhow::Result<Outcome>> + Send + 'static,
    {
        if self.job.is_some() {
            return;
        }
        self.error.clear();
        let status = Arc::new(Mutex::new(install::Status::from(label)));
        let cancel = Cancel::default();
        let (tx, rx) = mpsc::channel();
        self.job = Some(Job {
            status: status.clone(),
            cancel: cancel.clone(),
            rx,
        });
        let ctx = ui.ctx().clone();
        std::thread::spawn(move || {
            let result = crate::api::runtime()
                .block_on(work(status, cancel))
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub fn poll(&mut self, e: &mut Engine) {
        let Some(job) = &self.job else { return };
        let result = match job.rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Local operation stopped".into()),
            Ok(r) => r,
        };
        self.job = None;
        match result {
            Ok(Outcome::Benchmark(line))=>{self.results.insert(0,line);self.results.truncate(10);},
            Ok(Outcome::Done(msg)) => e.toast(msg, false),
            Ok(Outcome::Packages(files)) => self.files = files,
            Ok(Outcome::Model(m)) => {
                let id = e.set.local.add(m);
                if e.set.defaults.of(LOCAL).model.is_empty() {
                    e.set.defaults.of_mut(LOCAL).model = id;
                }
                e.set.found_connection(LOCAL);
                e.models[LOCAL.i()] = e.set.local.list();
                e.set.save();
                e.toast("Model added to Local.", false);
            }
            Err(err) => {
                self.error = err;
                e.toast("Check Settings › Local models for details.", true);
            }
        }
    }
    pub fn show(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine) {
        title(
            ui,
            t,
            "Local models",
            "Chat on this computer. Choose Local in the composer to use a model from your library.",
        );
        let info = self.hardware.get_or_insert_with(|| {
            let info = Arc::new(Mutex::new("Checking hardware…".into()));
            let dest = info.clone();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                *dest.lock().unwrap() = hardware();
                ctx.request_repaint();
            });
            info
        });
        ui.label(txt(info.lock().unwrap().clone(), t, -1., t.muted));
        if let Some(rx)=&self.pending && let Ok(sample)=rx.try_recv(){
            self.sample=Some(sample);self.pending=None;
        }
        if self.pending.is_none() && self.last_sample.is_none_or(|at|at.elapsed().as_secs()>=5){
            let (tx,rx)=mpsc::channel();self.pending=Some(rx);
            let ctx=ui.ctx().clone();
            self.last_sample=Some(std::time::Instant::now());
            std::thread::spawn(move||{let _=tx.send(local::performance::sample());ctx.request_repaint();});
        }
        if let Some(s)=&self.sample{
            ui.label(txt(s.label(),t,-1.,t.muted)).on_hover_text("System totals, sampled every five seconds while this page is open. Windows shows peak engine use and the busiest adapter’s dedicated memory.");
        }
        ui.ctx().request_repaint_after_secs(5.);

        ui.add_space(8.);
        let busy = e.sessions.iter().any(|s| s.busy(LOCAL));
        let running = local::status();
        let demo = util::design_preview();
        if demo {
            ui.label(txt(
                "Open your regular workspace to manage local models.",
                t,
                -1.,
                t.warn,
            ));
        }
        if let Some(job) = &self.job {
            let status = job.status.lock().unwrap().clone();
            let cancelling = job.cancel.load(Ordering::Relaxed);
            ui.horizontal_wrapped(|ui| {
                if t.anim { ui.spinner(); }
                ui.label(strong(&status.message, t, 0.));
                if cancelling {
                    ui.label(txt("Cancelling…", t, -1., t.muted));
                } else if plain(ui, t, "Cancel").clicked() {
                    job.cancel.store(true, Ordering::Relaxed);
                }
            });
            if let Some(fraction) = status.fraction {
                ui.scope(|ui| {
                    ui.visuals_mut().extreme_bg_color = t.line;
                    ui.add(ProgressBar::new(fraction).desired_height(8.).fill(t.accent).animate(t.anim && !cancelling));
                });
                if !status.detail.is_empty() {
                    ui.add(Label::new(txt(status.detail, t, -1., t.muted)).wrap());
                }
                ui.add_space(8.);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        if !self.error.is_empty() {
            ui.add(Label::new(txt(&self.error, t, -1., t.bad)).wrap());
            if plain(ui, t, "Dismiss").clicked() {
                self.error.clear();
            }
        }
        if busy || running.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        ui.add_enabled_ui(self.job.is_none() && !demo,|ui|{
            let mut on=e.set.is_on(LOCAL);
            let state=running.as_ref().map(|(id,s)|format!("{id} · {s}")).unwrap_or_else(||"Loads on first use. One model runs at a time.".into());
            row(ui,t,"Available in chat",&state,|ui|{
                if ui.add_enabled_ui(!busy,|ui|toggle(ui,t,&mut on,"Local in chat")).inner.changed(){
                    e.set.switch_connection(LOCAL,on);
                    if !on{e.revoke_api_terminal(LOCAL);local::unload();}
                }
                if running.is_some() && ui.add_enabled(!busy,Button::new("Unload")).clicked(){local::unload();}
            });
            card(ui,t,|ui|{
                ui.set_width(ui.available_width());
                ui.label(strong("Model engine",t,1.));
                let cfg=&mut e.set.local;
                if segmented(ui,t,"local-engine",&mut cfg.air,&[(false,"llama.cpp",t.accent),(true,"AirLLM · Low VRAM",t.accent)]){
                    self.files.clear(); self.repo.clear(); self.error.clear();
                }
                let air=cfg.air;
                if air{
                    ui.add(Label::new(txt("Text only. Generation can be very slow. Streams layers from disk and needs room for a second copy of the weights. Requires Python with venv and pip. PyTorch selects a supported GPU or CPU.",t,-1.,t.muted)).wrap());
                }else{
                    ui.horizontal_wrapped(|ui|{
                        ui.label(txt("GGUF models",t,-1.,t.muted));
                        ui.selectable_value(&mut cfg.cpu,false,"Vulkan GPU");
                        ui.selectable_value(&mut cfg.cpu,true,"CPU only");
                    });
                }
                let cpu=cfg.cpu;
                if cfg.ready(air){
                    ui.label(txt(format!("{}  Ready to load",ic::CHECK_CIRCLE),t,-0.5,t.good)).on_hover_text(cfg.program(air).display().to_string());
                }else if (air && !cfg.air_python.is_empty()) || (!air && !cfg.server.is_empty()){
                    ui.label(txt("Custom runtime missing. Change or clear it under Advanced.",t,-1.,t.warn));
                }else if ui.add_enabled_ui(!busy,|ui|primary(ui,t,if air{"Install AirLLM and PyTorch"}else{"Install llama.cpp"})).inner.clicked(){
                    let base=cfg.python.clone();
                    self.start(ui,"Installing runtime…",move|status,cancel|async move{
                        if air{install::air(&base,status,cancel)?}else{install::llama(cpu,status,cancel).await?}
                        Ok(Outcome::Done("Runtime installed."))
                    });
                }
                ui.add_space(8.);
                ui.separator();
                ui.label(strong("Get a model",t,1.));
                ui.horizontal_wrapped(|ui|{
                    for (name,id) in [("Qwen 0.5B","Qwen/Qwen2.5-0.5B-Instruct"),("Coder 7B","Qwen/Qwen2.5-Coder-7B-Instruct"),("Qwen 14B","Qwen/Qwen2.5-14B-Instruct")]{
                        if plain(ui,t,name).clicked(){self.repo=if air{id.into()}else{format!("{id}-GGUF")};self.files.clear();}
                    }
                });
                ui.add(Label::new(txt("Select a suggestion or enter a public Hugging Face repository to check file sizes.",t,-1.,t.muted)).wrap());
                if ui.add(TextEdit::singleline(&mut self.repo).hint_text("owner/repository").desired_width(f32::INFINITY)).changed(){self.files.clear();}
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(!self.repo.trim().is_empty(),Button::new("Browse files")).clicked(){
                        let repo=self.repo.trim().to_string();
                        self.start(ui,"Checking Hugging Face…",move|_,_|async move{Ok(Outcome::Packages(install::inspect(&repo,air).await?))});
                    }
                    if plain(ui,t,if air{"Import checkpoint folder"}else{"Import GGUF"}).clicked(){
                        let dialog=rfd::FileDialog::new();
                        let path=if air{dialog.pick_folder()}else{dialog.add_filter("GGUF",&["gguf"]).pick_file()};
                        if let Some(p)=path{self.start(ui,"Checking model…",move|_,_|async move{Ok(Outcome::Model(Model::import(&p,air)?))});}
                    }
                });
                let mut download=None;
                if let Some(first)=self.files.first(){
                    ui.hyperlink_to("Review model card and licence",format!("https://huggingface.co/{}",first.repo));
                    for p in &self.files{
                        ui.push_id(p.name(),|ui|{
                            let bytes=size(p.bytes());
                            row(ui,t,p.name(),&if air{format!("{bytes} download · allow {} on disk",size(p.bytes()*2))}else{format!("{bytes} download · about {bytes} of RAM or VRAM for weights, plus context")},|ui|{
                                if cfg.library.iter().any(|m|m.id==p.name() && m.bytes==p.bytes()){ui.label(txt("In library",t,-1.,t.good));}else if plain(ui,t,"Download").clicked(){download=Some(p.clone());}
                            });
                        });
                    }
                }
                if let Some(pkg)=download{
                    let folder=cfg.dir();
                    self.start(ui,"Preparing download…",move|status,cancel|async move{Ok(Outcome::Model(install::download(pkg,folder,status,cancel).await?))});
                }
                ui.collapsing("Advanced",|ui|{
                    ui.label(txt("Changes apply on the next load.",t,-1.,t.muted));
                    row(ui,t,"Context size","Larger contexts need more memory.",|ui|ui.add(DragValue::new(&mut cfg.context).range(2048..=131072).speed(128)));
                    row(ui,t,"Unload after idle","Minutes without a request. 0 keeps the model loaded.",|ui|ui.add(DragValue::new(&mut cfg.idle_minutes).range(0..=1440)));
                    if !air{
                        row(ui,t,"CPU threads","0 lets llama.cpp choose.",|ui|ui.add(DragValue::new(&mut cfg.threads).range(0..=256)));
                        if !cfg.cpu{row(ui,t,"GPU layers","−1 uses automatic offload. 0 uses the CPU.",|ui|ui.add(DragValue::new(&mut cfg.layers).range(-1..=999)));}
                    }
                    row(ui,t,"Download folder",&cfg.dir().display().to_string(),|ui|{
                        if plain(ui,t,"Choose").clicked() && let Some(path)=rfd::FileDialog::new().pick_folder(){cfg.folder=path;}
                    });
                    if air{
                        program(ui,t,"Python for setup",&mut cfg.python);
                        program(ui,t,"Use existing AirLLM Python",&mut cfg.air_python);
                    }else{program(ui,t,"Use existing llama-server",&mut cfg.server);}
                });
            });
            ui.add_space(16.);
            ui.label(strong("Library",t,2.));
            if e.set.local.library.is_empty(){
                ui.label(txt("Add a model to enable Local. The first model becomes your default.",t,-1.,t.muted));
            }
            let mut remove=None;
            let mut tune=None;
            for m in &e.set.local.library{
                ui.push_id(&m.id,|ui|{
                    ui.separator();
                    ui.add(Label::new(strong(&m.id,t,0.)).wrap()).on_hover_text(m.path.display().to_string());
                    ui.label(txt(format!("{} · {}",if m.air{"AirLLM"}else{"llama.cpp"},size(m.bytes)),t,-1.,t.muted));
                    ui.horizontal_wrapped(|ui|{
                        if ui.selectable_label(e.set.defaults.of(LOCAL).model==m.id,"Default").clicked(){e.set.defaults.of_mut(LOCAL).model=m.id.clone();}
                        if ui.add_enabled(!busy,Button::new("Load")).clicked(){
                            match e.set.local.spec(&m.id){
                                Err(error)=>self.error=error,
                                Ok(spec)=>self.start(ui,"Loading model…",move|_,cancel|async move{
                                    // Linux ties the child to the spawning thread. Use a long-lived runtime worker.
                                    crate::api::runtime().spawn(async move {
                                    let wait=async{while !cancel.load(Ordering::Relaxed){tokio::time::sleep(Duration::from_millis(200)).await;}};
                                    let connect=local::connect(spec);
                                    futures_util::pin_mut!(wait,connect);
                                    match futures_util::future::select(connect,wait).await{
                                        futures_util::future::Either::Left((result,_))=>{result?;Ok(Outcome::Done("Model loaded."))}
                                        _=>anyhow::bail!("Cancelled")
                                    }
                                    }).await?
                                }),
                            }
                        }
                        if !m.air && ui.add_enabled(!busy && self.sample.as_ref().is_some_and(|s|s.total>0),Button::new("Auto-tune"))
                            .on_hover_text("Set global context and thread count from available memory and this model’s size. Restore automatic GPU offload. Applies on next load.").clicked(){tune=Some(m.bytes);}
                        if ui.add_enabled(!busy,Button::new("Benchmark")).on_hover_text("Load locally and check one fixed counting task, first response time and generation rate.").clicked(){
                            match e.set.local.spec(&m.id){
                                Err(error)=>self.error=error,
                                Ok(spec)=>self.start(ui,"Benchmarking locally…",move|_,cancel|async move{
                                    crate::api::runtime().spawn(async move{
                                        let wait=async{while !cancel.load(Ordering::Relaxed){tokio::time::sleep(Duration::from_millis(200)).await;}};
                                        let run=local::performance::bench(spec);
                                        futures_util::pin_mut!(wait,run);
                                        match futures_util::future::select(run,wait).await{
                                            futures_util::future::Either::Left((result,_))=>Ok(Outcome::Benchmark(result?)),
                                            _=>anyhow::bail!("Cancelled")
                                        }
                                    }).await?
                                })
                            }
                        }
                        if plain(ui,t,"Show folder").clicked(){let _=open::that(if m.air{&m.path}else{m.path.parent().unwrap_or(&m.path)});}
                        if ui.add_enabled(!busy,Button::new("Remove")).on_hover_text("Remove from library. Files stay on disk.").clicked(){remove=Some(m.id.clone());}
                    });
                });
            }
            if let (Some(bytes),Some(sample))=(tune,&self.sample){
                sample.tune(&mut e.set.local,bytes);
                e.toast(format!("Next load · {} context · {} threads",e.set.local.context,e.set.local.threads),false);
            }
            if !self.results.is_empty(){
                ui.label(strong("Benchmarks this session",t,1.));
                ui.label(txt("One exact counting task, excluding model load. Memory is a system sample after generation.",t,-1.,t.muted));
                for line in &self.results{ui.add(Label::new(line).wrap().selectable(true));}
            }
            if let Some(id)=remove{
                if running.as_ref().is_some_and(|r|r.0==id){local::unload();}
                e.set.local.library.retain(|m|m.id!=id);
                if e.set.defaults.of(LOCAL).model==id{e.set.defaults.of_mut(LOCAL).model=e.set.local.library.first().map(|m|m.id.clone()).unwrap_or_default();}
                if e.set.local.library.is_empty(){e.set.switch_connection(LOCAL,false);e.set.known_connections.retain(|a|*a!=LOCAL);}
                e.revoke_api_terminal(LOCAL);
                e.models[LOCAL.i()]=e.set.local.list();
            }
            ui.add_space(16.);
            ui.label(strong("Permissions",t,2.));
            ui.add_enabled_ui(!busy,|ui|{
                row(ui,t,"Tandem tools for llama.cpp","Enable only for models with tool calling. AirLLM stays text only.",|ui|{
                    if toggle(ui,t,&mut e.set.local.tools,"Tandem tools").changed(){e.revoke_api_terminal(LOCAL);}
                });
                if e.set.local.tools {
                    let mut write=e.set.defaults.of(LOCAL).perm=="write";
                    row(ui,t,"Project write access","For new Code chats. Terminal commands still need approval.",|ui|{
                        if toggle(ui,t,&mut write,"Project write access").changed(){e.set.defaults.of_mut(LOCAL).perm=if write{"write"}else{"read"}.into();}
                    });
                }
            });
        });
    }
}

fn program(ui: &mut Ui, t: &Theme, label: &str, path: &mut String) {
    let hint = if path.is_empty() {
        "Automatic".to_owned()
    } else {
        path.clone()
    };
    row(ui, t, label, &hint, |ui| {
        if plain(ui, t, "Choose").clicked()
            && let Some(p) = rfd::FileDialog::new().pick_file()
        {
            *path = p.display().to_string();
        }
        if !path.is_empty() && plain(ui, t, "Clear").clicked() {
            path.clear();
        }
    });
}

fn hardware() -> String {
    let fallback = format!(
        "{} · {} CPU threads",
        std::env::consts::ARCH,
        std::thread::available_parallelism().map_or(1, usize::from)
    );
    #[cfg(windows)]
    if let Ok(out)=util::hidden(std::process::Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command",r#"
    $gpu=Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Video\*\0000' -ErrorAction SilentlyContinue | Where-Object DriverDesc | Sort-Object 'HardwareInformation.qwMemorySize' -Descending | Select-Object -First 1
    $ram=[math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory/1GB)
    if($ram){ "$ram GiB RAM" }
    if($gpu){ $gpu.DriverDesc; $v=[math]::Round($gpu.'HardwareInformation.qwMemorySize'/1GB); if($v){"$v GiB VRAM"} }
    "#])).output() && !out.stdout.is_empty(){
        return String::from_utf8_lossy(&out.stdout).lines().collect::<Vec<_>>().join(" · ")
    }
    #[cfg(target_os = "linux")]
    {
        let mut info = vec![fallback];
        if let Ok(s) = std::fs::read_to_string("/proc/meminfo")
            && let Some(kb) = s.split_whitespace().nth(1).and_then(|s| s.parse::<u64>().ok())
        {
            info.push(format!("{:.0} GiB RAM", kb as f64 / 1048576.));
        }
        if let Ok(cards) = std::fs::read_dir("/sys/class/drm") {
            for card in cards
                .flatten()
                .filter(|e| !e.file_name().to_string_lossy().contains('-'))
            {
                let device = card.path().join("device");
                if let Ok(driver) = std::fs::read_link(device.join("driver"))
                    && let Some(name) = driver.file_name()
                {
                    info.push(name.to_string_lossy().into_owned());
                }
                if let Ok(bytes) = std::fs::read_to_string(device.join("mem_info_vram_total"))
                    && let Ok(n) = bytes.trim().parse::<u64>()
                {
                    info.push(format!("{:.0} GiB VRAM", n as f64 / 1073741824.));
                }
            }
        }
        info.join(" · ")
    }
    #[cfg(not(target_os = "linux"))]
    fallback
}
