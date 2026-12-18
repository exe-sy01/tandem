//! Select installed skills for a project, then load the best matches for this turn.
use super::*;
use std::path::Path;

#[derive(Clone)]
pub(crate) struct SkillChoice {
    pub row: SkillRow,
    pub reason: &'static str,
    pub choice: Option<bool>,
    score: usize,
}

impl SkillChoice {
    pub fn enabled(&self) -> bool { self.choice.unwrap_or(self.score > 0) }
}

const ENGINES: &[&str] = &["unreal", "unity", "godot", "roblox", "phaser", "bevy", "pygame", "ebitengine", "threejs"];
const GAME: &[&str] = &[
    "game-ai", "game-docs", "game-feel", "game-loop", "game-ui-ux", "game-visuals",
    "ai-behavior-trees-utility-ai", "audio-design", "level-design", "input-systems",
    "asset-audit", "asset-spec", "balance-check", "camera-systems", "create-game-assets",
    "dialogue-systems", "physics-tuning", "playtest-report", "procedural-gen",
    "save-systems", "shader-programming", "team-audio", "team-combat", "team-level",
    "team-narrative", "team-polish", "team-qa", "team-ui",
];

fn terms(text: &str) -> HashSet<String> {
    // Keep acronyms when splitting project names such as FPSDemo or PuzzleGame.
    let mut spaced = String::with_capacity(text.len());
    let mut previous = ' ';
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_uppercase() && (previous.is_lowercase() || previous.is_uppercase() && chars.peek().is_some_and(|n| n.is_lowercase())) {
            spaced.push(' ');
        }
        spaced.push(c);
        previous = c;
    }
    let text = spaced.to_lowercase().replace("c++", "cpp").replace("c#", "csharp");
    let mut words: HashSet<_> = text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2).map(str::to_owned).collect();
    for (aliases, tags) in [
        ("ue5 ue4 uproject", "unreal"), ("blueprint blueprints bp", "blueprints unreal"),
        ("zombies zombie enemies enemy npcs npc", "ai"), ("behaviour behavior blackboard", "behavior trees ai"),
        ("fps shooter", "fps shooter"), ("hud menus menu interface", "ui"),
        ("controller keybindings keyboard gamepad controls", "input"),
        ("particles effects vfx", "niagara"), ("sounds sound music sfx", "audio"),
        ("shaders materials lighting", "shader visuals"), ("levels maps map", "level"),
        ("texture textures meshes models props environments assets", "assets visuals"),
        ("pathfinding patrol chasing navigation", "behavior ai"),
        ("movement responsiveness feedback", "feel"),
        ("animations animator", "animation"), ("tests testing", "testing tests"),
        ("gameplay gamedev videogame", "game"), ("packaging package shipping", "packaging"),
    ] {
        if aliases.split_whitespace().any(|w| words.contains(w)) { words.extend(tags.split_whitespace().map(str::to_owned)); }
    }
    if text.contains("first person") || text.contains("first-person") { words.insert("fps".into()); }
    words
}

struct Direction {
    project: HashSet<String>,
    task: HashSet<String>,
    game: bool,
    requested: String,
}

impl Direction {
    fn new(s: &Session, preset: Option<&crate::project::Preset>, query: &str) -> Self {
        let root = Path::new(&s.cwd);
        let mut context = util::base_name(&s.cwd);
        if let Some(p) = preset { context += &format!(" {} {} {}", p.title, p.brief, p.build); }
        for item in s.pinned().into_iter().chain(s.items.iter().rev().filter(|it| it.author == Author::User).take(4)) {
            if let Body::Text { text, .. } = &item.body { context += " "; context += &util::clip(text, 1500); }
        }
        let mut project = terms(&context);
        for (file, tag) in [("ProjectSettings/ProjectVersion.txt","unity"), ("project.godot","godot"),
            ("default.project.json","roblox"), ("Cargo.toml","rust"), ("tsconfig.json","typescript"),
            ("pyproject.toml","python"), ("go.mod","golang"), ("CMakeLists.txt","cpp")] {
            if root.join(file).is_file() { project.insert(tag.into()); }
        }
        if std::fs::read_dir(root).into_iter().flatten().flatten()
            .any(|entry| entry.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("uproject"))) {
            project.insert("unreal".into());
        }
        let followup = matches!(query.trim().trim_end_matches(['.', '!']).to_lowercase().as_str(),
            "continue" | "keep going" | "next" | "go ahead" | "do it" | "yes");
        let task = if followup {
            s.items.iter().rev().find_map(|item| match &item.body {
                Body::Text { text, .. } if item.author == Author::User && text.len() > 15 => Some(terms(&util::clip(text, 2000))),
                _ => None,
            }).unwrap_or_default()
        } else { terms(query) };
        let game = s.cfg.game_development || ENGINES.iter().chain(["game","games","shooter"].iter()).any(|&w| project.contains(w) || task.contains(w));
        Self { project, task, game, requested: query.to_lowercase() }
    }

    fn rank(&self, row: &SkillRow, choice: Option<bool>) -> (usize, &'static str) {
        let name = row.name.to_lowercase();
        let parts: Vec<_> = name.split(['-', '_', ' ']).filter(|p| !p.is_empty()).collect();
        let desc = row.desc.split("Not for").next().unwrap_or("").to_lowercase();
        let engine = parts.iter().find(|p| ENGINES.contains(p)).copied()
            .or_else(|| desc.contains("unreal engine").then_some("unreal"));
        let matches_engine = engine.is_some_and(|p| self.project.contains(p) || self.task.contains(p));
        if engine.is_some() && !matches_engine && choice.is_none() { return (0, "Other engine"); }
        let named = self.requested.split_whitespace().any(|w| w.strip_prefix('$') == Some(&name)) || self.requested.contains(&format!("{name} skill"));
        // Installed commands with ordinary names require an explicit match.
        if !named && choice.is_none() && matches!(name.as_str(),
            "help" | "start" | "settings" | "game" | "blueprint" | "cut" | "adopt" | "publish" | "estimate" | "router" | "synced" | "tweaks") {
            return (0, "Available");
        }
        let discipline = self.game && (GAME.contains(&name.as_str())
            || ["game development", "game design", "game studio", "video game"].iter().any(|p| desc.contains(p)));
        let genre = name == "fps-shooter" && (self.project.contains("fps") || self.task.contains("fps"));
        let meaningful = |p: &str| !ENGINES.contains(&p) && !["game","games","team","create","design","systems","core","skill","dev","use","for","and","the","with","from","to","best","practices","patterns","build","development"].contains(&p);
        let hits = |words: &HashSet<String>| parts.iter().copied().filter(|p| meaningful(p) && words.contains(*p)).count();
        let direct = hits(&self.task);
        let related = hits(&self.project);
        let exact = named || self.task.contains(&name) || parts.len() > 1 && parts.iter().all(|p| self.task.contains(*p));
        let specialty = matches_engine || discipline || genre || row.scope == "project";
        let language = parts.first().is_some_and(|first|
            ["rust","python","typescript","golang","cpp","csharp"].contains(first) && self.project.contains(*first));
        let strong = direct > 0 && (specialty || language || direct >= 2 || parts.len() == 1);
        let specialized = matches_engine && self.task.iter()
            .filter(|w| w.len() >= 4 && !["game","unreal","unity","godot","make","with","this","that","from","build","help","need","want","please"].contains(&w.as_str()))
            .filter(|w| desc.contains(w.as_str())).take(2).count() == 2;
        let project_match = related > 0 && (specialty || related >= 2 || parts.len() == 1);
        let (base, reason) = if exact { (120, "Named in task") }
            else if strong || specialized { (80, "Task match") }
            else if language { (18, "Project language") }
            else if choice == Some(true) { (32, "Enabled here") }
            else if genre { (30, "Genre") }
            else if matches_engine { (25, "Engine") }
            else if project_match { (20, "Project direction") }
            else if discipline { (10, "Game development") }
            else if row.scope == "project" { (8, "Project skill") }
            else { return (0, "Available"); };
        (base + direct * 10 + related.min(3) * 3 + usize::from(matches_engine) * 6, reason)
    }
}

impl Engine {
    pub(crate) fn project_skill_choices(&self, i: usize, agent: Option<Agent>, query: &str) -> Vec<SkillChoice> {
        let s = &self.sessions[i];
        if s.cfg.talk || util::is_talk_dir(&s.cwd) { return vec![]; }
        let key = crate::project::key(&s.cwd);
        let prefs = self.set.project_skills.get(&key);
        let direction = Direction::new(s, self.set.project_presets.get(&key), if agent.is_some() { query } else { "" });
        let filter = query.trim().to_lowercase();
        let team = match agent {
            Some(a) => self.skill_sources(a, true),
            None => self.team().into_iter().filter(|a| s.cfg.of(*a).skills != SkillMode::Off)
                .flat_map(|a| self.skill_sources(a, true)).collect(),
        };
        let mut seen = HashSet::new();
        let mut sources = HashSet::new();
        let mut results = vec![];
        for a in team.into_iter().filter(|a| sources.insert(a.i())) {
            for row in &self.skills[a.i()] {
                if !self.in_scope(i, row) { continue; }
                let name = row.name.to_lowercase();
                if !seen.insert(name.clone()) { continue; }
                let choice = prefs.and_then(|p| p.get(&name)).copied();
                let (score, reason) = direction.rank(row, choice);
                if agent.is_none() && !query.trim().is_empty() {
                    if !name.contains(&filter) && !row.desc.to_lowercase().contains(&filter) { continue; }
                } else if score == 0 && choice.is_none() { continue; }
                results.push(SkillChoice { row: row.clone(), score, reason, choice });
            }
        }
        results.sort_by(|a,b| b.score.cmp(&a.score).then_with(|| a.row.name.cmp(&b.row.name)));
        results
    }

    pub(crate) fn set_project_skill(&mut self, i: usize, name: &str, choice: Option<bool>) {
        let key = crate::project::key(&self.sessions[i].cwd);
        let prefs = self.set.project_skills.entry(key.clone()).or_default();
        match choice {
            Some(enabled) => { prefs.insert(name.to_lowercase(), enabled); }
            None => { prefs.remove(&name.to_lowercase()); }
        }
        if prefs.is_empty() { self.set.project_skills.remove(&key); }
        if choice == Some(false) {
            for s in self.sessions.iter_mut().filter(|s| s.loaded && crate::project::key(&s.cwd) == key) {
                for a in Agent::ALL { s.cfg.of_mut(a).active_skills.retain(|x| !x.name.eq_ignore_ascii_case(name)); }
            }
        }
        self.set.save();
    }

    pub(super) fn prepare_skills(&mut self, i: usize, a: Agent) {
        let s = &mut self.sessions[i];
        let Some(query) = s.run[a.i()].skill_query.take() else { return };
        if s.cfg.talk || s.cfg.of(a).skills != SkillMode::Auto || self.set.api_text_only.contains(&a)
            || s.run[a.i()].pending.is_none() { return; }
        let choices = self.project_skill_choices(i, Some(a), &query);
        let s = &mut self.sessions[i];
        let mut guidance = String::new();
        let mut extra = Vec::new();
        let team_task = query.to_lowercase().contains("team");
        let mut count = 0;
        for choice in choices.into_iter().filter(|c| c.choice != Some(false)) {
            let row = choice.row;
            let explicit = choice.choice == Some(true);
            let orchestrator = row.name.starts_with("team-") && !team_task;
            if count >= 3 || guidance.len() >= 20000 || ((choice.score < 80 || orchestrator) && !explicit) {
                if extra.len() < 48 { extra.push(util::one_line(&row.name, 64)); }
                continue;
            }
            let main = Path::new(&row.path);
            let path = if main.is_dir() { main.join("SKILL.md") } else { main.to_path_buf() };
            if !path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("SKILL.md")) { continue; }
            if row.scope == "project" && !crate::project::key(&path.to_string_lossy()).starts_with(&format!("{}/", crate::project::key(&s.cwd))) { continue; }
            let Ok(body) = std::fs::read_to_string(&path) else { continue };
            if body.starts_with("---") && body.split("---").nth(1).is_some_and(|header|
                header.lines().any(|line| line.trim() == "disable-model-invocation: true")) { continue; }
            if body.trim().is_empty() { continue; }
            let budget = (24000 - guidance.len()).min(12000);
            let excerpt = util::clip(&body, budget);
            guidance += &format!("\nSkill {} from {}\n{}\n", row.name, row.agent.name(), excerpt);
            if excerpt.len() < body.len() { guidance += "Read the remaining instructions with skill_read before relying on this skill.\n"; }
            if !s.cfg.of(a).active_skills.iter().any(|x| x.path == row.path) {
                s.run[a.i()].auto_paths.push(row.path.clone());
                s.cfg.of_mut(a).active_skills.push(ActiveSkill { name: row.name.clone(), path: row.path, source: row.agent });
            }
            s.run[a.i()].record_skill(&row.name);
            count += 1;
        }
        if !extra.is_empty() {
            guidance += &format!("\nOther project skills available via skill_toggle when relevant: {}.\n", extra.join(", "));
        }
        if !guidance.is_empty() && let Some((text, _)) = &mut s.run[a.i()].pending {
            text.insert_str(0, &format!("<project_skills>\nApply relevant guidance to this task. Follow the user's scope and permissions.\n{guidance}</project_skills>\n\n"));
        }
    }
}
