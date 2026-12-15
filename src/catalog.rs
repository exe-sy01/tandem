//! Add-ons every agent can use, not only Claude: skill collections and MCP servers picked
//! from the ClaudeMod directory (claudemod.com). Hooks, slash commands and plugins there
//! only work inside Claude Code, so they are left out.
//!
//! Skills are fetched with a shallow `git clone` into a cache folder, shown to the user,
//! and copied only into the skill folders of the agents the user picks.
use std::path::{Path, PathBuf};

pub struct McpPick {
    pub name: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub link: &'static str,
    /// The program and its arguments, as run on macOS or Linux.
    pub run: &'static [&'static str],
    /// Keys the server needs, entered by the user.
    pub env: &'static [&'static str],
    /// A one-time setup command, run in a terminal tab where the user can watch and answer it.
    pub setup: &'static [&'static str],
}

pub const MCP: &[McpPick] = &[
    McpPick { name: "context7", title: "Context7", about: "Current documentation for the libraries in use, so answers don't rely on outdated APIs.", link: "https://github.com/upstash/context7", run: &["npx", "-y", "@upstash/context7-mcp"], env: &[], setup: &[] },
    McpPick { name: "playwright", title: "Playwright", about: "Drive a real browser: open pages, click, fill forms, take screenshots and test web apps.", link: "https://github.com/microsoft/playwright-mcp", run: &["npx", "-y", "@playwright/mcp@latest"], env: &[], setup: &[] },
    McpPick { name: "sequential-thinking", title: "Sequential Thinking", about: "A scratchpad for working through hard problems step by step, with room to revise.", link: "https://github.com/modelcontextprotocol/servers/tree/main/src/sequentialthinking", run: &["npx", "-y", "@modelcontextprotocol/server-sequential-thinking"], env: &[], setup: &[] },
    McpPick { name: "memory", title: "Memory", about: "A local knowledge graph the agents can store facts in and recall them across chats.", link: "https://github.com/modelcontextprotocol/servers/tree/main/src/memory", run: &["npx", "-y", "@modelcontextprotocol/server-memory"], env: &[], setup: &[] },
    McpPick { name: "fetch", title: "Fetch", about: "Read web pages as clean Markdown.", link: "https://github.com/modelcontextprotocol/servers/tree/main/src/fetch", run: &["uvx", "mcp-server-fetch"], env: &[], setup: &[] },
    McpPick { name: "basic-memory", title: "Basic Memory", about: "Local-first notes in Markdown files that the agents read and write, and you can edit too.", link: "https://github.com/basicmachines-co/basic-memory", run: &["uvx", "basic-memory", "mcp"], env: &[], setup: &[] },
    McpPick { name: "firecrawl", title: "Firecrawl", about: "Scrape and crawl websites into structured text. Needs a Firecrawl key.", link: "https://github.com/firecrawl/firecrawl-mcp-server", run: &["npx", "-y", "firecrawl-mcp"], env: &["FIRECRAWL_API_KEY"], setup: &[] },
    McpPick { name: "exa", title: "Exa Search", about: "Web search tuned for agents. Needs an Exa key.", link: "https://github.com/exa-labs/exa-mcp-server", run: &["npx", "-y", "exa-mcp-server"], env: &["EXA_API_KEY"], setup: &[] },
    McpPick { name: "notion", title: "Notion", about: "Search, read and write pages in your Notion workspace. Needs a Notion integration token.", link: "https://github.com/makenotion/notion-mcp-server", run: &["npx", "-y", "@notionhq/notion-mcp-server"], env: &["NOTION_TOKEN"], setup: &[] },
    #[cfg(not(windows))]
    McpPick { name: "voicemode", title: "VoiceMode", about: "Talk with the agents out loud: speech to text and text to speech, run on this PC with Whisper and Kokoro. Run Set up once first to install the local voice services.", link: "https://github.com/mbailey/voicemode", run: &["uvx", "--refresh", "--from", "voice-mode", "voicemode-mcp-launcher"], env: &[], setup: &["uvx", "voice-mode-install"] },
];

impl McpPick {
    /// The program and its arguments for this PC. On Windows, npx and uvx are scripts that
    /// agents can only start through cmd.
    pub fn launch(&self) -> (String, Vec<String>) {
        let mut v: Vec<String> = self.run.iter().map(|s| s.to_string()).collect();
        if cfg!(windows) && matches!(self.run[0], "npx" | "uvx") {
            v.splice(0..0, ["cmd".to_string(), "/c".to_string()]);
        }
        let first = v.remove(0);
        (first, v)
    }
    /// The setup command for this PC, if the server has one.
    pub fn setup_cmd(&self) -> Option<(String, Vec<String>)> {
        let (first, rest) = self.setup.split_first()?;
        Some((first.to_string(), rest.iter().map(|s| s.to_string()).collect()))
    }
}

pub struct SkillSource {
    pub title: &'static str,
    pub about: &'static str,
    pub repo: &'static str,
    pub guide: Option<(&'static str, &'static str)>,
}

pub const SKILLS: &[SkillSource] = &[
    SkillSource { guide: None, title: "Anthropic skills", about: "The official library: documents, spreadsheets, slides, PDFs, front-end design, testing web apps and more.", repo: "https://github.com/anthropics/skills" },
    SkillSource { guide: None, title: "Superpowers", about: "A disciplined workflow: brainstorm, plan, test first, debug systematically, then review.", repo: "https://github.com/obra/superpowers" },
    SkillSource { guide: None, title: "Everything Claude Code", about: "Patterns for front end, back end, end-to-end tests, test-driven work and security reviews.", repo: "https://github.com/affaan-m/everything-claude-code/tree/main/skills" },
    SkillSource { guide: None, title: "Taste", about: "Steers front-end work away from generic-looking interfaces.", repo: "https://github.com/Leonxlnx/taste-skill" },
    SkillSource { guide: None, title: "Trail of Bits", about: "Security auditing and vulnerability research skills from a security firm.", repo: "https://github.com/trailofbits/skills" },
    SkillSource { guide: None, title: "Context engineering kit", about: "Techniques for keeping an agent's context focused on long tasks.", repo: "https://github.com/NeoLabHQ/context-engineering-kit" },
    SkillSource { guide: None, title: "DevOps", about: "Docker, Kubernetes, Terraform, CI pipelines and cloud infrastructure.", repo: "https://github.com/akin-ozer/cc-devops-skills" },
    SkillSource { guide: None, title: "Scientific skills", about: "Data analysis, bioinformatics, chemistry and scientific writing.", repo: "https://github.com/K-Dense-AI/scientific-agent-skills" },
    SkillSource { guide: None, title: "Marketing skills", about: "Copywriting, SEO, conversion, analytics and pricing.", repo: "https://github.com/coreyhaines31/marketingskills" },
    SkillSource { guide: None, title: "Video toolkit", about: "Make and edit videos from code.", repo: "https://github.com/digitalsamba/claude-code-video-toolkit" },
];

pub const ANIMATION: &[SkillSource] = &[
    SkillSource { title: "Motion Canvas", about: "Animate diagrams and narrated sequences with Motion Canvas.", repo: "https://github.com/motion-canvas/motion-canvas", guide: Some(("motion-canvas", "Split the scene into named cues. Keep references to animated nodes, sequence dependent transitions and run independent moves together. Check scrubbing across cues and render a short segment at delivery resolution to catch clipped labels or audio drift.")) },
    SkillSource { title: "Motion", about: "Browse Motion’s repository maintenance skills for fixing and improving its code.", repo: "https://github.com/motiondivision/motion", guide: None },
    SkillSource { title: "Ola", about: "Smooth changing numeric targets with Ola.", repo: "https://github.com/franciscop/ola", guide: Some(("ola", "Keep one interpolator alive across input events. Update its target on input and sample it during painting. Test rapid reversals and idle settling, and stop requesting frames once the visible value has settled.")) },
    SkillSource { title: "Anime.js", about: "Build DOM and SVG timelines with Anime.js.", repo: "https://github.com/juliangarnier/anime", guide: Some(("anime-js", "Check the installed major version before choosing imports and timeline syntax. Give each animated property one owner. Test interruption and replay from the middle, and restore transformed elements on teardown.")) },
    SkillSource { title: "Manim", about: "Render mathematical explanations with Manim Community Edition.", repo: "https://github.com/ManimCommunity/manim", guide: Some(("manim", "Plan transitions around stable mathematical objects. Keep matching terms separate when transforming formulas. Render a low-quality preview to check LaTeX dependencies, label collisions and reading time before the final export.")) },
    SkillSource { title: "Shifty", about: "Tween JavaScript values with Shifty.", repo: "https://github.com/jeremyckahn/shifty", guide: Some(("shifty", "Separate the interpolated state from rendering. Track each tween so a replacement can start at its current value. Exercise cancellation and completion separately and verify stale callbacks cannot reset newer state.")) },
    SkillSource { title: "Two.js", about: "Create and animate vector scenes with Two.js.", repo: "https://github.com/jonobr1/two.js", guide: Some(("two-js", "Choose the renderer around the target output. Group shapes in local coordinates and update existing objects on each tick. Check resize, pixel density and disposal by mounting the scene twice.")) },
    SkillSource { title: "Lottie Web", about: "Play and control exported Lottie animations in the browser.", repo: "https://github.com/airbnb/lottie-web", guide: Some(("lottie-web", "Check the JSON asset paths and renderer support for masks and effects. Wait for readiness before seeking. Test a paused frame and loop boundary, respect reduced motion and destroy players on unmount.")) },
    SkillSource { title: "TweenJS", about: "Sequence property animations with CreateJS TweenJS.", repo: "https://github.com/CreateJS/TweenJS", guide: Some(("tweenjs", "Identify who drives the ticker before adding an update loop. Keep overlapping tweens from writing the same property. Test pause, resume and scene removal for duplicate callbacks.")) },
    SkillSource { title: "LUME", about: "Build interactive 3D web scenes with LUME.", repo: "https://github.com/lume/lume", guide: Some(("lume", "Map the scene hierarchy and distinguish element sizing from world transforms. Verify camera framing after resize and asset loading. Remove input listeners and render tasks when elements leave the page.")) },
    SkillSource { title: "gifenc", about: "Encode animated GIFs from RGBA frames using gifenc.", repo: "https://github.com/mattdesl/gifenc", guide: Some(("gifenc", "Choose a shared palette for stable colors or per-frame palettes for changing scenes. Map pixels to palette indices and reserve transparency deliberately. Decode the result and check frame delays, disposal and loop seams.")) },
    SkillSource { title: "Konva", about: "Build editable canvas scenes with Konva.", repo: "https://github.com/konvajs/konva", guide: Some(("konva", "Separate static and interactive layers. Convert pointer coordinates through the inverse scene transform for zoomed editing. Test drag, resize and undo after panning and verify export at the requested pixel ratio.")) },
    SkillSource { title: "Remotion skills", about: "Build React videos, captions and compositions with Remotion.", repo: "https://github.com/remotion-dev/skills", guide: None },
];

pub const GAME_STUDIO: &[SkillSource] = &[
    SkillSource { title: "Claude Code Game Studios", about: "Browse game production workflows for planning, design, engineering and review.", repo: "https://github.com/Donchitos/Claude-Code-Game-Studios", guide: None },
    SkillSource { title: "Game development agent skills", about: "Explore game development skills by discipline, engine and production task.", repo: "https://github.com/gamedev-skills/awesome-gamedev-agent-skills", guide: None },
    SkillSource { title: "Unity MCP", about: "Browse skills for working with Unity through MCP and importing Blender assets.", repo: "https://github.com/CoplayDev/unity-mcp", guide: None },
    SkillSource { title: "Godot MCP", about: "Work with Godot projects through the Godot MCP server.", repo: "https://github.com/Coding-Solo/godot-mcp", guide: Some(("godot-mcp", "Confirm the connected project and Godot version. Inspect available server tools and scene ownership before changing nodes. Run the affected scene and check debugger output and saved resources after reopening.")) },
    SkillSource { title: "Blender MCP", about: "Edit Blender scenes through an MCP connection.", repo: "https://github.com/ahujasid/mcp-for-blender", guide: Some(("blender-mcp", "Confirm the open blend file and target collection. Record object names, transforms and units before edits. Check the result in a viewport capture and verify modifiers and linked data remain intact.")) },
    SkillSource { title: "Phaser", about: "Explore Phaser skills for scenes, input, animation and gameplay systems.", repo: "https://github.com/phaserjs/phaser", guide: None },
    SkillSource { title: "Bevy", about: "Build games with Bevy’s Rust entity component system.", repo: "https://github.com/bevyengine/bevy", guide: Some(("bevy", "Match examples to the locked Bevy version. Decide which systems need fixed steps and express dependencies with explicit ordering. Test state re-entry for duplicate entities and check query conflicts on startup.")) },
    SkillSource { title: "Three.js", about: "Build and optimize interactive WebGL scenes with Three.js.", repo: "https://github.com/mrdoob/three.js", guide: Some(("three-js", "Keep camera aspect and drawing buffer size synchronized. Check material color spaces and scene lighting separately. Measure draw calls and texture counts before and after scene changes and dispose resources owned by the departing scene.")) },
    SkillSource { title: "Three.js game skills", about: "Browse Three.js workflows for game mechanics, 3D generation and graphics.", repo: "https://github.com/majidmanzarpour/threejs-game-skills", guide: None },
    SkillSource { title: "ComfyUI", about: "Prepare reproducible ComfyUI workflows for game assets.", repo: "https://github.com/Comfy-Org/ComfyUI", guide: Some(("comfyui", "Identify the graph format, model filenames and custom node dependencies. Record seed, dimensions and sampling settings. Validate one output for framing and alpha before batching, and preserve the working graph alongside the asset.")) },
    SkillSource { title: "Blender skills", about: "Explore Blender modeling, animation and add-on development skills.", repo: "https://github.com/EL4CTEO/blender-skills", guide: None },
    SkillSource { title: "TRELLIS.2", about: "Prepare image-to-3D assets with TRELLIS.2.", repo: "https://github.com/microsoft/TRELLIS.2", guide: Some(("trellis-2", "Check the available runtime and GPU budget before choosing resolution. Test one isolated subject with a readable silhouette. Inspect exported geometry, UVs, texture channels and scale in the target engine before batching.")) },
    SkillSource { title: "Tiled", about: "Build tile maps and integrate Tiled exports.", repo: "https://github.com/mapeditor/tiled", guide: Some(("tiled", "Match the loader to map orientation, layer encoding and external tilesets. Decode tile flip flags before resolving IDs against firstgid. Verify a flipped tile, a collision object and an offset layer in the game.")) },
    SkillSource { title: "LDtk", about: "Design levels and import LDtk worlds into a game.", repo: "https://github.com/deepnight/ldtk", guide: Some(("ldtk", "Check whether levels are embedded or external. Preserve stable instance identifiers and apply world and layer offsets once. Validate IntGrid collisions and entity references across a level boundary.")) },
    SkillSource { title: "AI game devtools", about: "Compare AI tools for a specific game asset pipeline.", repo: "https://github.com/Yuan-ManX/ai-game-devtools", guide: Some(("ai-game-devtools", "Filter candidates by asset type, engine import format and local or hosted execution. Check current licensing and data handling at each original project. Compare a representative export on editability and cleanup effort.")) },
    SkillSource { title: "MagicTools", about: "Find game development tools and assets for a production task.", repo: "https://github.com/ellisonleao/magictools", guide: Some(("magictools", "Start with the production bottleneck and target platforms. Follow directory entries to maintained upstream projects. Compare supported versions, export formats and licensing, and flag any manual conversion steps.")) },
    SkillSource { title: "3D resources", about: "Find reusable 3D models, materials and environment resources.", repo: "https://github.com/devanshutak25/3d-resources", guide: Some(("3d-resources", "Filter by target renderer, triangle budget and texture requirements. Verify each asset’s license at its original page and record attribution. Check scale, axes and material channels with one import before recommending a collection.")) },
    SkillSource { title: "Awesome GameDev", about: "Research engines, libraries and learning resources for a game.", repo: "https://github.com/Calinou/awesome-gamedev", guide: Some(("awesome-gamedev", "Narrow the directory by platform, language and project constraints. Verify compatibility against upstream releases. Distinguish tutorials from reusable code and summarize integration costs for the strongest candidates.")) },
    SkillSource { title: "jsfxr", about: "Synthesize retro game sound effects with jsfxr.", repo: "https://github.com/chr15m/jsfxr", guide: Some(("jsfxr", "Tune the amplitude envelope and pitch sweep around the gameplay cue. Keep reproducible parameter sets for variants. Compare levels during rapid repeated playback and check exported audio for clipping or abrupt tails.")) },
];

impl SkillSource {
    /// Local instructions for projects that don't ship their own skills.
    pub fn preview(&self) -> Option<Found> {
        let (slug, steps) = self.guide?;
        let name = format!("tandem-{slug}");
        let body = format!("---\nname: {name}\ndescription: {}\n---\n\n# {} · Tandem guide\n\n{steps}\n\nProject reference: {}\n", self.about, self.title, self.repo);
        Some(Found { name, desc: self.about.into(), dir: None, body })
    }
}


/// Where to find more, for the user to browse themselves.
pub const DIRECTORY: &str = "https://www.claudemod.com/browse?category=skill";

/// A GitHub link split into the address to clone, a branch, and a folder inside the repo.
#[derive(Debug, PartialEq)]
pub struct Source {
    pub clone: String,
    pub branch: Option<String>,
    pub sub: String,
    pub slug: String,
}

pub fn parse_github(link: &str) -> Option<Source> {
    let l = link.trim().trim_end_matches('/');
    let rest = l.strip_prefix("https://github.com/").or_else(|| l.strip_prefix("github.com/"))?;
    let mut parts = rest.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?.trim_end_matches(".git");
    let ok = |s: &str| !s.is_empty() && !s.starts_with(['.', '-']) && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if !ok(owner) || !ok(repo) {
        return None;
    }
    let (mut branch, mut sub) = (None, String::new());
    if matches!(parts.next(), Some("tree" | "blob")) {
        branch = parts.next().filter(|b| ok(b)).map(String::from);
        branch.as_ref()?;
        let rest: Vec<&str> = parts.collect();
        if rest.iter().any(|p| *p == ".." || p.is_empty()) {
            return None;
        }
        sub = rest.join("/");
        // A link to the SKILL.md file itself means its folder.
        if sub.ends_with("SKILL.md") {
            sub = sub.trim_end_matches("SKILL.md").trim_end_matches('/').to_string();
        }
    }
    Some(Source { clone: format!("https://github.com/{owner}/{repo}.git"), branch, sub, slug: format!("{owner}-{repo}") })
}

#[derive(Clone, Debug)]
pub struct Found {
    pub name: String,
    pub desc: String,
    pub dir: Option<PathBuf>,
    pub body: String,
}

/// Download a repository and list the skills in it. Runs on a background thread.
pub fn fetch(link: &str) -> Result<Vec<Found>, String> {
    let src = parse_github(link).ok_or("Paste a GitHub link, such as https://github.com/owner/repo")?;
    let git = crate::snap::git().ok_or("Git is not installed")?;
    let dir = std::env::temp_dir().join("tandem-skill-sources").join(&src.slug);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("Could not clear the old download: {e}"))?;
    }
    std::fs::create_dir_all(dir.parent().unwrap_or(&dir)).map_err(|e| e.to_string())?;
    let mut c = std::process::Command::new(git);
    crate::util::quiet(&mut c);
    c.args(["-c", "core.hooksPath=", "clone", "--depth", "1", "--no-tags"]);
    if let Some(b) = &src.branch {
        c.args(["--branch", b]);
    }
    c.arg(&src.clone).arg(&dir).env("GIT_TERMINAL_PROMPT", "0");
    let out = c.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let msg = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Could not download it: {}", crate::util::one_line(msg.trim(), 200)));
    }
    let root = if src.sub.is_empty() { dir.clone() } else { dir.join(&src.sub) };
    if !root.starts_with(&dir) || !root.is_dir() {
        return Err("That folder isn't in the repository".into());
    }
    let found = scan(&root);
    if found.is_empty() {
        return Err("No skills there: a skill is a folder with a SKILL.md file in it".into());
    }
    Ok(found)
}

/// The skills in a folder already on this PC, sorted by name.
pub fn scan(root: &Path) -> Vec<Found> {
    let mut found = vec![];
    find_skills(root, 0, &mut found);
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.dedup_by(|a, b| a.name == b.name);
    found
}

fn find_skills(dir: &Path, depth: u32, out: &mut Vec<Found>) {
    if depth > 6 || out.len() >= 400 {
        return;
    }
    let md = dir.join("SKILL.md");
    if let Ok(body) = std::fs::read_to_string(&md) {
        let fallback = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let (name, desc) = front(&body);
        let name = name.filter(|n| crate::ui::prefs::valid_name(n)).unwrap_or(fallback);
        if crate::ui::prefs::valid_name(&name) {
            out.push(Found { name, desc: desc.unwrap_or_default(), dir: Some(dir.to_path_buf()), body });
        }
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut subs: Vec<PathBuf> = rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect();
    subs.sort();
    for s in subs {
        let n = s.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if n == ".git" || n == "node_modules" {
            continue;
        }
        find_skills(&s, depth + 1, out);
    }
}

/// The name and description from a skill's front matter.
pub fn front(body: &str) -> (Option<String>, Option<String>) {
    let mut lines = body.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (None, None);
    }
    let (mut name, mut desc) = (None, None);
    let mut in_desc = false;
    for l in lines {
        if l.trim() == "---" {
            break;
        }
        let unq = |s: &str| s.trim().trim_matches('"').trim_matches('\'').to_string();
        if let Some(v) = l.strip_prefix("name:") {
            name = Some(unq(v));
            in_desc = false;
        } else if let Some(v) = l.strip_prefix("description:") {
            let v = v.trim();
            in_desc = v.is_empty() || v == ">" || v == "|" || v == ">-" || v == "|-";
            desc = Some(if in_desc { String::new() } else { unq(v) });
        } else if in_desc && l.starts_with([' ', '\t']) {
            let d = desc.get_or_insert_default();
            if !d.is_empty() {
                d.push(' ');
            }
            d.push_str(l.trim());
        } else {
            in_desc = false;
        }
    }
    (name.filter(|n| !n.is_empty()), desc.filter(|d| !d.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_sources_and_guide_previews() {
        assert_eq!((ANIMATION.len(), GAME_STUDIO.len()), (13, 19));
        let mut repos = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        for source in ANIMATION.iter().chain(GAME_STUDIO) {
            assert!(repos.insert(parse_github(source.repo).unwrap().slug));
            if let Some(skill) = source.preview() {
                assert!(skill.dir.is_none());
                assert!(crate::ui::prefs::valid_name(&skill.name));
                assert!(names.insert(skill.name.clone()));
                assert!(skill.body.contains(source.repo));
                assert_eq!(front(&skill.body), (Some(skill.name), Some(skill.desc)));
            }
        }
        assert_eq!(names.len(), 24);
    }

    #[test]
    fn github_links_are_understood() {
        let s = parse_github("https://github.com/anthropics/skills").unwrap();
        assert_eq!((s.clone.as_str(), s.branch, s.sub.as_str()), ("https://github.com/anthropics/skills.git", None, ""));
        let s = parse_github("https://github.com/affaan-m/everything-claude-code/tree/main/skills/e2e-testing/").unwrap();
        assert_eq!((s.branch.as_deref(), s.sub.as_str()), (Some("main"), "skills/e2e-testing"));
        let s = parse_github("https://github.com/o/r/blob/main/a/SKILL.md").unwrap();
        assert_eq!(s.sub, "a");
        for bad in ["https://gitlab.com/o/r", "https://github.com/o", "https://github.com/o/r/tree/main/../x", "https://github.com/-o/r", "https://github.com/o/r;rm"] {
            assert!(parse_github(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn front_matter_is_read() {
        let (n, d) = front("---\nname: tdd\ndescription: \"Test first\"\n---\n# x");
        assert_eq!((n.as_deref(), d.as_deref()), (Some("tdd"), Some("Test first")));
        let (_, d) = front("---\nname: a\ndescription: >\n  one\n  two\nlicense: x\n---\n");
        assert_eq!(d.as_deref(), Some("one two"));
        assert_eq!(front("# no front matter"), (None, None));
    }

    #[test]
    fn skills_are_found_in_nested_folders() {
        let root = std::env::temp_dir().join(format!("tandem-cat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (p, body) in [("skills/a/SKILL.md", "---\nname: alpha\ndescription: A\n---\n"), ("skills/a/inner/SKILL.md", "---\nname: hidden\n---\n"), ("b/SKILL.md", "no front"), (".git/c/SKILL.md", "x")] {
            let f = root.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, body).unwrap();
        }
        let mut out = vec![];
        find_skills(&root, 0, &mut out);
        let mut names: Vec<_> = out.iter().map(|f| f.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["alpha", "b"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn npx_servers_start_through_cmd_on_windows() {
        let (exe, args) = MCP[0].launch();
        if cfg!(windows) {
            assert_eq!((exe.as_str(), args[..2].join(" ")), ("cmd", "/c npx".into()));
        } else {
            assert_eq!(exe, "npx");
        }
        assert!(MCP.iter().all(|m| crate::ui::prefs::valid_name(m.name)));
    }
}
