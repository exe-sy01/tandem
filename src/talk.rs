//! Working out when one agent is speaking to another, rather than about them.
use crate::model::Agent;

/// Words that can come before a name when speaking to someone: "Yes, Claude."
const OPENERS: [&str; 18] = [
    "hey", "hi", "hello", "yes", "no", "ok", "okay", "agreed", "right", "sure", "so", "and", "but", "now", "good point", "over to you", "your turn", "back to you",
];
/// After "Claude, ..." these continue a sentence about Claude.
const ABOUT: [&str; 28] = [
    "who", "which", "whose", "and", "or", "but", "on", "meanwhile", "however", "for", "in", "as", "like", "by", "too", "also", "not", "though", "instead", "with", "then", "chatgpt", "claude", "grok", "cursor",
    "gemini", "has", "is",
];

/// Code and quotations mention names without addressing anyone.
fn prose(text: &str) -> String {
    let mut out = String::new();
    let mut fence = false;
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence || t.starts_with('>') {
            out.push('\n');
            continue;
        }
        let mut code = false;
        for c in line.chars() {
            if c == '`' {
                code = !code;
                out.push('`');
            } else if !code {
                out.push(c);
            }
        }
        out.push('\n');
    }
    out
}

/// Does this reply speak to `to`?
pub fn addresses(text: &str, to: Agent) -> bool {
    let t = prose(text).to_ascii_lowercase();
    let (handles, name): (&[&str], &str) = match to {
        Agent::Claude => (&["claude"], "claude"),
        Agent::Codex => (&["chatgpt", "gpt", "codex"], "chatgpt"),
        Agent::Grok => (&["grok"], "grok"),
        // An everyday word in code, so only an @ speaks to it.
        Agent::Cursor => (&["cursor"], ""),
        other => return mentions(&t, &other.name().to_ascii_lowercase()),
    };
    handles.iter().any(|h| mentions(&t, h)) || !name.is_empty() && t.match_indices(name).any(|(i, _)| vocative(&t, i, name.len()))
}

/// An explicit @name. Not an email address or a package such as @claude/sdk.
fn mentions(t: &str, h: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    t.match_indices('@').any(|(i, _)| {
        let Some(rest) = t[i + 1..].strip_prefix(h) else { return false };
        let mut after = rest.chars();
        let end = match after.next() {
            Some('/' | '-') => false,
            Some('.') => !after.next().is_some_and(word),
            Some(c) => !word(c),
            None => true,
        };
        end && !t[..i].chars().next_back().is_some_and(|c| word(c) || c == '/' || c == '`')
    })
}

fn vocative(t: &str, at: usize, len: usize) -> bool {
    let (before, after) = (&t[..at], &t[at + len..]);
    let after = after.trim_start_matches(['*', '_']);
    let Some(next) = after.chars().next() else { return false };
    // The sentence so far, and the rest of the paragraph.
    let start = before.rfind(['.', '!', '?', ':', '\n', ';', '(', ')']).map_or(0, |n| n + 1);
    let lead = before[start..].trim_matches(|c: char| c.is_whitespace() || "*_#->•–—".contains(c)).trim_end_matches(',').trim();
    let tail = &after[next.len_utf8()..];
    let para = tail.split("\n\n").next().unwrap_or("");
    let opener = OPENERS.contains(&lead);
    if lead.is_empty() || opener {
        let word: String = tail.trim_start_matches([' ', '*', '_']).chars().take_while(|c| c.is_alphanumeric()).collect();
        match next {
            ',' => return !ABOUT.contains(&word.as_str()),
            ':' | '—' | '–' => return opener || para.contains('?') || para.split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "you" | "your" | "please")),
            '.' | '!' | '?' => return opener,
            _ => {}
        }
    }
    // "What do you think, Claude?"
    next == '?' && before.trim_end().ends_with(',')
}

#[cfg(test)]
mod tests {
    use super::*;
    const G: Agent = Agent::Codex;
    const C: Agent = Agent::Claude;

    #[test]
    fn speaking_to_the_partner() {
        for t in [
            "@ChatGPT can you check this?",
            "Done.\n\nOver to @ChatGPT.",
            "ChatGPT, the new placement code is the part to review: `spawnSet`.",
            "**Still open:** ChatGPT, do you accept hand-picked lots?",
            "It loaded too. ChatGPT, if you edit it, it needs a restart.",
            "**ChatGPT:** could you plan this part?",
            "What do you think, ChatGPT?",
            "Hey ChatGPT, look at this",
        ] {
            assert!(addresses(t, G), "{t}");
        }
        assert!(addresses("Yes, Claude. The survey can suggest locations.", C));
        assert!(addresses("- Claude, write the parser", C));
    }

    #[test]
    fn speaking_about_the_partner() {
        for t in [
            "I agree with ChatGPT's plan.",
            "ChatGPT, which reviewed this, found two bugs.",
            "ChatGPT, on the other hand, prefers the first.",
            "ChatGPT wrote that part.",
            "I'll compare this with ChatGPT.",
            "**ChatGPT:** prefers option two.",
            "Write to me@chatgpt.com",
            "Install `@chatgpt` or @chatgpt/sdk",
            "```\n@ChatGPT\n```",
            "> ChatGPT, do this",
            "Thanks, ChatGPT.",
        ] {
            assert!(!addresses(t, G), "{t}");
        }
        assert!(!addresses("I'll run Claude Code, then check.", C));
        assert!(!addresses("ChatGPT, please look.", C));
        assert!(addresses("@Grok and @Cursor, please look.", Agent::Grok) && addresses("@Grok and @Cursor, please look.", Agent::Cursor));
        assert!(!addresses("Cursor, then the caret, moves right.", Agent::Cursor));
        assert!(!addresses("Grok wrote that.", Agent::Grok));
    }
}
