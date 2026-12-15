//! Isolated sample workspace for Design Preview.
use super::*;

pub(super) fn seed(e: &mut Engine) -> anyhow::Result<()> {
    let folder = util::data_dir().join("Workspace");
    std::fs::create_dir_all(&folder)?;
    let path = folder.to_string_lossy();
    e.set.undo = false;
    e.set.off = vec![Agent::Grok, Agent::Cursor];
    for (title, user, claude, gpt) in [
        (
            "Provider connections",
            "How should I switch from a subscription to an API key?",
            "Keep the sign-in route visible beside the provider name. That lets you see which account a turn will use.",
            "The provider picker can fill in the endpoint. Each provider should remember its own model.",
        ),
        (
            "Review checklist",
            "What should a reviewer see before approving a build?",
            "Show the exact revision, the files that changed, and the commands that ran.",
            "Keep the verdict beside the evidence. A newer patch should ask for a fresh review.",
        ),
        (
            "Designing our workspace",
            "I want to see what the team is doing and still have room to read. How would you arrange this workspace?",
            "Give the conversation the most room. Keep project evidence one click away and let me hide the chat list when I need to focus.",
            "I’d put connections in the left rail. I should be able to switch providers and come straight back to the same draft.",
        ),
    ] {
        let id = e.create(&path);
        e.set_title(&id, title);
        let i = e.idx(&id).unwrap();
        for (author, text) in [(Author::User, user), (Author::Claude, claude), (Author::Codex, gpt)] {
            let s = &mut e.sessions[i];
            let pos = s.push(Item::new(
                author,
                Body::Text { text: text.into(), to: (author == Author::User).then_some(Target::PAIR), files: vec![], peer: false },
            ));
            if author != Author::User {
                s.items[pos].turn = if author == Author::Claude { 1 } else { 2 };
            }
        }
        e.set.last_session = id;
    }
    let i = e.idx(&e.set.last_session).unwrap();
    e.save_project_preset(
        i,
        crate::project::Preset {
            title: "Workspace design".into(),
            brief: "Help the team plan and review changes together. Keep the provider picker and project evidence within reach.".into(),
            ..Default::default()
        },
        false,
    );
    e.publish_artifact(i,"Workspace brief","markdown",Some(Agent::Claude),b"# Workspace brief\n\n- Give the transcript room to breathe.\n- Keep sign-in and API billing routes visible.\n- Keep project artifacts close to the conversation.").map_err(anyhow::Error::msg)?;
    e.toasts.clear();
    e.flush(true);
    e.set.save();
    Ok(())
}

pub(super) fn seed_review(e: &mut Engine) -> anyhow::Result<()> {
    let folder = util::data_dir().join("Workspace");
    std::fs::create_dir_all(&folder)?;
    let old = e.set.last_session.clone();
    let replace_selection = e.idx(&old).is_none_or(|i| e.sessions[i].title == "Designing our workspace");
    let id = e.create(&folder.to_string_lossy());
    e.set_title(&id, "Shipping the provider picker");
    let i = e.idx(&id).unwrap();
    let s = &mut e.sessions[i];
    let entries = [
        (
            Author::User,
            "Before we ship the provider picker, walk me through switching from a subscription to a direct API. What should I be able to see before I press Send?",
        ),
        (
            Author::Claude,
            "### Make the account visible\nKeep the provider and model together in the composer. I should be able to tell which account pays for the next message.\n\n- **Subscription** uses the CLI sign-in.\n- **Direct API** uses the key saved for that provider.\n\nKeep my draft in place while I switch.",
        ),
        (
            Author::Codex,
            "### Review the handoff\nI’d test one conversation across both routes. Select a provider, pick a model, then switch back. The draft and each provider’s model choice should survive.\n\nThe acceptance checklist is in **Project → Artifacts**.",
        ),
    ];
    let now = util::now();
    for (n, (author, text)) in entries.into_iter().enumerate() {
        let pos = s.push(Item::new(author, Body::Text { text: text.into(), to: (n == 0).then_some(Target::PAIR), files: vec![], peer: false }));
        s.items[pos].turn = n as u64;
        s.items[pos].ts = now - 180 + 60 * n as i64;
    }
    s.preview = "Review the account, model and draft before sending.".into();
    e.publish_artifact(i,"Provider switch acceptance checklist","markdown",Some(Agent::Codex),b"# Provider switch\n\n- Show the account and model in the composer.\n- Keep the current draft when switching.\n- Restore the model last selected for each provider.").map_err(anyhow::Error::msg)?;
    e.set.last_session = if replace_selection { id } else { old };
    e.set.demo_revision = 2;
    e.flush(true);
    e.set.save();
    Ok(())
}
