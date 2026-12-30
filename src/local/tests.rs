use super::*;

#[test]
fn local_round_trip() {
    use crate::model::{Agent, Target};
    let a = Agent::Local;
    assert_eq!(a.author().agent(), Some(a));
    assert_eq!(Agent::named("Local"), Some(a));
    let t = a.target();
    assert_eq!(
        serde_json::from_str::<Target>(&serde_json::to_string(&t).unwrap()).unwrap(),
        t
    );
    let mut s = serde_json::to_value(crate::settings::Settings::default()).unwrap();
    s["palette"]["agents"].as_array_mut().unwrap().pop();
    s["defaults"]["connections"].as_array_mut().unwrap().pop();
    s.as_object_mut().unwrap().remove("local");
    let cfg: crate::settings::Settings = serde_json::from_value(s).unwrap();
    assert!(!cfg.is_on(a) && !cfg.local.air && !cfg.local.tools);
    assert_eq!(cfg.defaults.of(a).perm, "read");
}
#[test]
fn local_import() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("test.gguf");
    fs::write(&path, b"invalid").unwrap();
    assert!(Model::import(&path, false).is_err());
    fs::write(&path, b"GGUF").unwrap();
    let mut c = Config::default();
    let m = Model::import(&path, false).unwrap();
    let id = c.add(m.clone());
    assert_eq!(id, c.add(m));
    assert_eq!(c.list().len(), 1);
    c.tools = true;
    assert!(c.tools_for(&id));
    c.library[0].air = true;
    assert!(!c.tools_for(&id));
}
#[test]
#[ignore = "Downloads real test weights into an isolated TANDEM_DATA directory"]
fn smoke() {
    assert!(std::env::var_os("TANDEM_DATA").is_some());
    let air = std::env::var_os("CHECK_AIR").is_some();
    let status = install::Progress::default();
    let cancel = install::Cancel::default();
    let mut cfg = Config::default();
    if air {
        cfg.air_python = std::env::var("CHECK_AIR").unwrap();
    }
    cfg.context = 4096;
    crate::api::runtime().block_on(async {
        if !air {install::llama(false,status.clone(),cancel.clone()).await.unwrap();}
        let repo=if air{"Qwen/Qwen2.5-0.5B-Instruct"}else{"Qwen/Qwen2.5-0.5B-Instruct-GGUF"};
        let folder=cfg.dir();
        let saved=root().join(if air{"air.json"}else{"gguf.json"});
        let model:Model=if saved.exists(){serde_json::from_slice(&fs::read(&saved).unwrap()).unwrap()}else{
            let pkg=install::inspect(repo,air).await.unwrap().into_iter().find(|p|air || p.name().contains("q4_k_m")).unwrap();
            let model=install::download(pkg,folder,status,cancel).await.unwrap();
            fs::write(saved,serde_json::to_vec(&model).unwrap()).unwrap();
            model
        };
        let id=cfg.add(model);
        let conn=connect(cfg.spec(&id).unwrap()).await.unwrap();
        assert!(!unload());
        let url=conn.url.clone();
        drop(conn);
        let conn=connect(cfg.spec(&id).unwrap()).await.unwrap();
        assert_eq!(conn.url,url);
        drop(conn);
        let (tx,rx)=std::sync::mpsc::channel();
        let turn=crate::api::Turn{window:8192,
            cache:false, provider:crate::api::LOCAL, model:id,
            system:"Reply concisely.".into(),history:vec![],game_briefs:vec![],
            prompt:"Reply with the single word Hello.".into(),images:vec![],tools:vec![],
            session:"local-check".into(),run:1,tx,
        };
        let _task=turn.start_local(&cfg).unwrap();
        let mut text=String::new();
        let mut finished=false;
        loop {
            use crate::model::{Msg,Ev};
            match rx.recv_timeout(Duration::from_secs(180)).unwrap() {
                Msg::Agent{ev:Ev::TextDelta{text:piece,..},..}=>text.push_str(&piece),
                Msg::Agent{ev:Ev::TextDone{text:reply,..},..}=>{
                    assert_eq!(text,reply);
                    finished=true;
                }
                Msg::Agent{ev:Ev::TurnDone{error},..}=>{assert_eq!(error,None);break}
                Msg::Agent{ev:Ev::ApiSpend(..),..}=>panic!("local turn charged as API usage"),
                _=>{}
            }
        }
        println!("{text} {:?}",super::status());
        assert!(finished && !text.trim().is_empty());
        assert!(unload());
        assert!(super::status().is_none());
    });
}
