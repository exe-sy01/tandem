//! Child-process-only Blender startup path. No changes to Blender preferences.
use std::{ffi::OsString, fs, path::PathBuf, process::Command};

pub fn dir(chat: &str) -> PathBuf {
    let id = chat
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    crate::util::data_dir()
        .join("blender")
        .join(format!("chat-{id}"))
}

fn install(chat: &str) -> std::io::Result<PathBuf> {
    let folder = dir(chat).join("scripts/startup");
    fs::create_dir_all(&folder)?;
    let file = folder.join("tandem_recorder.py");
    let bridge = include_str!("ui/studio/bridge.py");
    let sampler =
        &bridge[bridge.find("def snapshot(").unwrap()..bridge.find("def update(").unwrap()];
    let source = include_str!("ui/studio/record.py").replace("# SAMPLER", sampler);
    if fs::read(&file).ok().as_deref() != Some(source.as_bytes()) {
        let mut tmp = tempfile::NamedTempFile::new_in(&folder)?;
        std::io::Write::write_all(&mut tmp, source.as_bytes())?;
        tmp.persist(&file)?;
    }
    Ok(file)
}

pub fn scripts(chat: &str) -> Option<OsString> {
    let file = install(chat).ok()?;
    let old = std::env::var_os("BLENDER_SYSTEM_SCRIPTS").unwrap_or_default();
    std::env::join_paths(
        std::env::split_paths(&old)
            .filter(|p| !p.as_os_str().is_empty())
            .chain([file.parent()?.parent()?.to_owned()]),
    )
    .ok()
}
pub fn configure(cmd: &mut Command, chat: &str) {
    if let Some(paths) = scripts(chat) {
        cmd.env("BLENDER_SYSTEM_SCRIPTS", paths);
    }
}
pub fn guidance(chat: &str) -> String {
    let Ok(file) = install(chat) else {
        return String::new();
    };
    let path = serde_json::to_string(&file.to_string_lossy()).unwrap();
    format!(
        "\nFor local Blender modeling, Tandem records mesh updates automatically in child Blender processes. Preserve BLENDER_SYSTEM_SCRIPTS. For an existing Blender MCP window, embedded bpy, or a shell that drops that variable, wrap each modeling script in Python with import runpy and 'with runpy.run_path({path})[\"record\"]() as checkpoint:' (indent your modeling code). Call checkpoint() at major stages inside the block. Pass these instructions to Blender subagents. Use bpy.context.view_layer.update() at milestones when editing data directly. Respect user opt-outs and existing permissions. Never include the local helper in delivered project files."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_chats_and_scoped_environment() {
        let chat = uuid::Uuid::new_v4().to_string();
        let mut cmd = Command::new("blender");
        configure(&mut cmd, &chat);
        assert!(cmd.get_envs().any(|(k, _)| k == "BLENDER_SYSTEM_SCRIPTS"));
        assert_ne!(dir("../outside"), dir("outside"));
        assert!(dir("../outside").starts_with(crate::util::data_dir().join("blender")));
        assert!(guidance(&chat).contains("runpy"));
        let data = fs::read_to_string(install(&chat).unwrap()).unwrap();
        assert!(data.contains("def snapshot(") && !data.contains("__TANDEM_FOLDER__"));
    }
}
