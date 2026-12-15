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
}

pub const SKILLS: &[SkillSource] = &[
    SkillSource { title: "Anthropic skills", about: "The official library: documents, spreadsheets, slides, PDFs, front-end design, testing web apps and more.", repo: "https://github.com/anthropics/skills" },
    SkillSource { title: "Superpowers", about: "A disciplined workflow: brainstorm, plan, test first, debug systematically, then review.", repo: "https://github.com/obra/superpowers" },
    SkillSource { title: "Everything Claude Code", about: "Patterns for front end, back end, end-to-end tests, test-driven work and security reviews.", repo: "https://github.com/affaan-m/everything-claude-code/tree/main/skills" },
    SkillSource { title: "Taste", about: "Steers front-end work away from generic-looking interfaces.", repo: "https://github.com/Leonxlnx/taste-skill" },
    SkillSource { title: "Trail of Bits", about: "Security auditing and vulnerability research skills from a security firm.", repo: "https://github.com/trailofbits/skills" },
    SkillSource { title: "Context engineering kit", about: "Techniques for keeping an agent's context focused on long tasks.", repo: "https://github.com/NeoLabHQ/context-engineering-kit" },
    SkillSource { title: "DevOps", about: "Docker, Kubernetes, Terraform, CI pipelines and cloud infrastructure.", repo: "https://github.com/akin-ozer/cc-devops-skills" },
    SkillSource { title: "Scientific skills", about: "Data analysis, bioinformatics, chemistry and scientific writing.", repo: "https://github.com/K-Dense-AI/scientific-agent-skills" },
    SkillSource { title: "Marketing skills", about: "Copywriting, SEO, conversion, analytics and pricing.", repo: "https://github.com/coreyhaines31/marketingskills" },
    SkillSource { title: "Video toolkit", about: "Make and edit videos from code.", repo: "https://github.com/digitalsamba/claude-code-video-toolkit" },
];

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
    pub dir: PathBuf,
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
            out.push(Found { name, desc: desc.unwrap_or_default(), dir: dir.to_path_buf(), body });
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
