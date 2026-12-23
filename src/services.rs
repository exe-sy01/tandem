//! Read-only discovery. Only fixed directory URLs are fetched; queries stay local.
use serde::Serialize;
use std::{collections::HashSet, fs, path::Path, sync::Mutex, time::Duration};

const APIS: &str = "public-apis/public-apis";
const FREE: &str = "ripienaar/free-for-dev";
const MAX_BYTES: usize = 3_000_000;
static REFRESH: Mutex<()> = Mutex::new(());

#[derive(Serialize, Debug)]
pub struct Entry {
    pub source: &'static str,
    pub category: String,
    pub name: String,
    pub url: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth: Option<String>,
}

#[derive(Serialize, Debug, Default)]
pub struct Results {
    pub matches: Vec<Entry>,
    pub warnings: Vec<String>,
}

fn parse(source: &'static str, markdown: &str) -> Vec<Entry> {
    let mut category = "";
    let mut entries = Vec::new();
    for line in markdown.lines().map(str::trim) {
        if line.starts_with('#') {
            category = line.trim_start_matches('#').trim();
            continue;
        }
        if category.is_empty() {
            continue;
        }
        let item = if source == APIS {
            line.strip_prefix('|')
        } else {
            line.strip_prefix(['*', '-'])
        };
        let Some((name, rest)) = item
            .and_then(|s| s.trim_start().strip_prefix('['))
            .and_then(|s| s.split_once("]("))
        else {
            continue;
        };
        let Some((link, rest)) = rest.split_once(')') else {
            continue;
        };
        let Ok(url) = reqwest::Url::parse(link.trim()) else {
            continue;
        };
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            continue;
        }
        let (description, auth) = if source == APIS {
            let fields: Vec<_> = rest
                .trim()
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            if fields.len() != 4 {
                continue;
            }
            (
                fields[0],
                Some(crate::util::one_line(fields[1].trim_matches('`'), 40)),
            )
        } else {
            (rest.trim_start_matches([' ', '-', '–', '—']), None)
        };
        if name.is_empty() || name.len() > 120 || url.as_str().len() > 500 {
            continue;
        }
        entries.push(Entry {
            source,
            category: crate::util::one_line(category, 90),
            name: name.into(),
            url: url.to_string(),
            description: crate::util::one_line(description, 320),
            auth,
        });
    }
    entries
}

async fn download(source: &'static str) -> anyhow::Result<String> {
    let mut response = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()?
        .get(format!(
            "https://raw.githubusercontent.com/{source}/master/README.md"
        ))
        .send()
        .await?
        .error_for_status()?;
    let mut bytes = vec![];
    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(bytes.len() + chunk.len() <= MAX_BYTES);
        bytes.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8(bytes)?)
}

fn load(
    source: &'static str,
    folder: &Path,
    offline: bool,
    warnings: &mut Vec<String>,
) -> Vec<Entry> {
    let file = folder.join(format!("{}.md", source.split_once('/').unwrap().1));
    let meta = fs::metadata(&file)
        .ok()
        .filter(|m| m.len() <= MAX_BYTES as u64);
    let cached = meta
        .as_ref()
        .and_then(|_| fs::read_to_string(&file).ok())
        .map(|s| parse(source, &s))
        .unwrap_or_default();
    let fresh = meta
        .and_then(|m| m.modified().ok())
        .and_then(|m| m.elapsed().ok())
        .is_some_and(|age| age < Duration::from_secs(86400));
    if fresh && !cached.is_empty() {
        return cached;
    }
    if !offline
        && let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        && let Ok(text) = rt.block_on(download(source))
    {
        let entries = parse(source, &text);
        if !entries.is_empty() {
            let tmp = file.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
            if fs::create_dir_all(folder)
                .and_then(|_| fs::write(&tmp, text))
                .and_then(|_| fs::rename(&tmp, &file))
                .is_err()
            {
                let _ = fs::remove_file(&tmp);
                warnings.push(format!("Could not cache {source}"));
            }
            return entries;
        }
    }
    warnings.push(if cached.is_empty() {
        format!("{source} unavailable")
    } else {
        format!("Using older cached results from {source}")
    });
    cached
}

fn rank(entries: Vec<Entry>, query: &str, limit: usize) -> Vec<Entry> {
    let mut query = query.to_lowercase();
    let mut keyless = false;
    for phrase in [
        "no api key",
        "no key",
        "without an api key",
        "without api key",
        "no auth",
        "keyless",
    ] {
        if query.contains(phrase) {
            keyless = true;
            query = query.replace(phrase, " ");
        }
    }
    let words: Vec<_> = query
        .split_whitespace()
        .filter(|w| {
            !matches!(
                *w,
                "free" | "api" | "apis" | "for" | "a" | "the" | "and" | "service" | "services"
            )
        })
        .collect();
    let mut scored = vec![];
    for entry in entries {
        let no_auth = entry
            .auth
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case("no"));
        if keyless && !no_auth {
            continue;
        }
        let name = entry.name.to_lowercase();
        let category = entry.category.to_lowercase();
        let desc = entry.description.to_lowercase();
        let mut score = 0;
        for word in &words {
            let mut weight = if name == *word {
                24
            } else if name.contains(word) {
                5
            } else {
                0
            };
            weight += if category == *word {
                9
            } else if category.contains(word) {
                4
            } else {
                0
            };
            if desc.contains(word) {
                weight += 2;
            }
            if weight == 0 {
                score = 0;
                break;
            }
            score += weight;
        }
        if score > 0 || words.is_empty() {
            scored.push((score + i32::from(no_auth), entry));
        }
    }
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    let mut seen = HashSet::new();
    scored
        .into_iter()
        .map(|(_, e)| e)
        .filter(|e| seen.insert(e.url.clone()))
        .take(limit)
        .collect()
}

/// Call on a worker thread. Serialize refreshes across simultaneous agent requests.
pub fn search(query: &str, source: &str, limit: usize) -> Result<Results, String> {
    let query = query.trim();
    if query.len() < 2 || query.len() > 120 || query.split_whitespace().count() > 10 {
        return Err("Use a short keyword such as weather or PostgreSQL".into());
    }
    let sources: &[&str] = match source {
        "apis" => &[APIS],
        "services" => &[FREE],
        "all" => &[APIS, FREE],
        _ => return Err("Choose all, apis or services".into()),
    };
    let offline = crate::util::design_preview() || std::env::var_os("TANDEM_OFFLINE").is_some();
    let dir = crate::util::cache_dir().join("directories");
    let mut results = Results::default();
    let guard = REFRESH.lock().unwrap_or_else(|e| e.into_inner());
    let entries: Vec<_> = sources
        .iter()
        .flat_map(|s| load(s, &dir, offline, &mut results.warnings))
        .collect();
    drop(guard);
    if entries.is_empty() {
        return Err(results.warnings.join(". "));
    }
    results.matches = rank(entries, query, limit.clamp(1, 12));
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rank_and_deduplicate() {
        let text = "### Weather\n| [A](https://a.test) | Forecast | `apiKey` | Yes | No |\n| [B](https://b.test) | Radar | No | Yes | Yes |\n| [Duplicate](https://b.test/) | Radar | No | Yes | Yes |\n| [Spam](javascript:void) | Promo | No | Yes | Yes |";
        let entries = parse(APIS, text);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].auth.as_deref(), Some("apiKey"));
        assert_eq!(rank(parse(APIS, text), "weather no key", 8).len(), 1);
        let results = rank(entries, "free Weather API", 8);
        assert_eq!(results.len(), 2);
        assert_eq!(rank(results, "weather radar", 1)[0].name, "B");
    }

    #[test]
    fn offline_cache_and_missing_source() {
        let dir = crate::util::data_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("free-for-dev.md");
        fs::write(
            &file,
            "## Databases\n  * [Example](https://db.test) - Postgres storage",
        )
        .unwrap();
        let mut warnings = vec![];
        let cached = load(FREE, &dir, true, &mut warnings);
        assert_eq!(cached[0].description, "Postgres storage");
        assert!(warnings.is_empty());
        assert!(load(APIS, &dir, true, &mut warnings).is_empty());
        assert_eq!(warnings.len(), 1);
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
