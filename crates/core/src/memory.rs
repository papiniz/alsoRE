use crate::agents::AgentId;
use crate::gateway::group;
use crate::{fsx, Env};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const START: &str = "<!-- alsore:rules:start -->";
const END: &str = "<!-- alsore:rules:end -->";
const OLD_START: &str = "<!-- re-workbench:rules:start -->";
const OLD_END: &str = "<!-- re-workbench:rules:end -->";

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MemoryFile {
    pub agent: AgentId,
    pub path: PathBuf,
    pub label: String,
    pub kind: &'static str,
    pub exists: bool,
    pub size: u64,
    pub modified: i64,
}

fn describe(agent: AgentId, path: PathBuf, label: String, kind: &'static str) -> MemoryFile {
    let meta = std::fs::metadata(&path).ok();
    MemoryFile {
        agent,
        label,
        kind,
        exists: meta.is_some(),
        size: meta.as_ref().map_or(0, |m| m.len()),
        modified: meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs() as i64),
        path,
    }
}

fn markdown_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("md")))
        .collect();
    out.sort();
    out
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn list(env: &Env, projects: &[PathBuf]) -> Vec<MemoryFile> {
    let mut out = Vec::new();
    for agent in [AgentId::ClaudeCode, AgentId::Codex, AgentId::Opencode, AgentId::Antigravity, AgentId::Freepi, AgentId::FreepiDesktop] {
        let rules = agent.rules_path(env);
        let label = file_name(&rules);
        out.push(describe(agent, rules, label, "rules"));
    }
    for file in markdown_in(&env.home.join(".claude/rules")) {
        let label = format!("rules/{}", file_name(&file));
        out.push(describe(AgentId::ClaudeCode, file, label, "rules"));
    }
    for file in markdown_in(&env.home.join(".gemini/config/rules")) {
        let label = format!("rules/{}", file_name(&file));
        out.push(describe(AgentId::Antigravity, file, label, "rules"));
    }
    let agents_md = env.home.join(".gemini/AGENTS.md");
    if agents_md.exists() {
        out.push(describe(AgentId::Antigravity, agents_md, "AGENTS.md".into(), "rules"));
    }
    if let Ok(entries) = std::fs::read_dir(env.home.join(".claude/projects")) {
        let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            let project = file_name(&dir);
            for file in markdown_in(&dir.join("memory")) {
                let label = format!("{project} / {}", file_name(&file));
                out.push(describe(AgentId::ClaudeCode, file, label, "memory"));
            }
        }
    }
    for project in projects {
        let name = file_name(project);
        for (agent, rel) in [
            (AgentId::ClaudeCode, "CLAUDE.md"),
            (AgentId::Codex, "AGENTS.md"),
            (AgentId::Antigravity, "GEMINI.md"),
        ] {
            let path = project.join(rel);
            if path.exists() {
                out.push(describe(agent, path, format!("{name} / {rel}"), "rules"));
            }
        }
    }
    out
}

fn allowed(env: &Env, projects: &[PathBuf], path: &Path) -> Result<()> {
    if list(env, projects).iter().any(|f| f.path == path) {
        Ok(())
    } else {
        bail!("this file is not a known agent memory file")
    }
}

pub fn read(env: &Env, projects: &[PathBuf], path: &Path) -> Result<String> {
    allowed(env, projects, path)?;
    Ok(fsx::read_opt(path)?.unwrap_or_default())
}

pub fn write(env: &Env, projects: &[PathBuf], path: &Path, content: &str) -> Result<()> {
    allowed(env, projects, path)?;
    fsx::write_tracked(env, path, Some(content), "memory edit")?;
    Ok(())
}

pub fn delete(env: &Env, projects: &[PathBuf], path: &Path) -> Result<()> {
    allowed(env, projects, path)?;
    if path.exists() {
        fsx::write_tracked(env, path, None, "memory delete")?;
    }
    Ok(())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Rule {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub agents: BTreeSet<AgentId>,
}

pub fn load_rules(env: &Env) -> Result<Vec<Rule>> {
    fsx::read_json(&env.data.join("rules.json"))
}

pub fn save_rules(env: &Env, rules: &[Rule]) -> Result<()> {
    fsx::write_json(&env.data.join("rules.json"), &rules)
}

fn render_block(rules: &[&Rule]) -> String {
    let mut out = format!("{START}\n## Rules\n\n");
    for rule in rules {
        let label = if rule.kind == "dont" { "Do not" } else { "Do" };
        let text = rule.text.replace(START, "").replace(END, "");
        let mut lines = text.trim().lines();
        out.push_str(&format!("- {label}: {}\n", lines.next().unwrap_or("")));
        for line in lines {
            out.push_str(&format!("  {line}\n"));
        }
    }
    out.push_str(END);
    out
}

fn upsert_block(original: &str, block: Option<&str>) -> Result<String> {
    let original = original.replace(OLD_START, START).replace(OLD_END, END);
    let original = original.as_str();
    let eol = if original.contains("\r\n") { "\r\n" } else { "\n" };
    let block = block.map(|b| b.replace('\n', eol));
    let start = original.find(START);
    let end = original.find(END);
    match (start, end) {
        (Some(s), Some(e)) if s < e => {
            let head = &original[..s];
            let tail = &original[e + END.len()..];
            Ok(match block {
                Some(b) => format!("{head}{b}{tail}"),
                None => {
                    let head = head.trim_end();
                    let tail = tail.trim_start();
                    match (head.is_empty(), tail.is_empty()) {
                        (true, true) => String::new(),
                        (true, false) => tail.to_string(),
                        (false, true) => format!("{head}{eol}"),
                        (false, false) => format!("{head}{eol}{eol}{tail}"),
                    }
                }
            })
        }
        (None, None) => Ok(match block {
            Some(b) if original.trim().is_empty() => format!("{b}{eol}"),
            Some(b) => format!("{}{eol}{eol}{b}{eol}", original.trim_end()),
            None => original.to_string(),
        }),
        _ => bail!("the rules block markers in this file are damaged; fix them by hand first"),
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Change {
    pub agents: Vec<AgentId>,
    pub path: PathBuf,
    pub before: Option<String>,
    pub after: Option<String>,
    pub warning: Option<&'static str>,
}

pub fn preview(env: &Env, rules: &[Rule]) -> Result<Vec<Change>> {
    let mut out = Vec::new();
    for agent in [AgentId::ClaudeCode, AgentId::Codex, AgentId::Opencode, AgentId::Antigravity, AgentId::Freepi, AgentId::FreepiDesktop] {
        let mine: Vec<&Rule> = rules
            .iter()
            .filter(|r| !r.text.trim().is_empty() && r.agents.iter().any(|a| group(*a) == agent))
            .collect();
        let path = agent.rules_path(env);
        let before = fsx::read_opt(&path)?;
        let block = (!mine.is_empty()).then(|| render_block(&mine));
        let text = upsert_block(before.as_deref().unwrap_or(""), block.as_deref())?;
        let after = (!text.is_empty()).then_some(text);
        if after == before {
            continue;
        }
        let warning = (agent == AgentId::Opencode
            && before.is_none()
            && AgentId::ClaudeCode.rules_path(env).exists())
        .then_some("opencode-shadows-claude");
        let agents = if agent == AgentId::Antigravity {
            vec![AgentId::Antigravity, AgentId::AntigravityIde]
        } else {
            vec![agent]
        };
        out.push(Change { agents, path, before, after, warning });
    }
    Ok(out)
}

pub fn apply(env: &Env, rules: &[Rule]) -> Result<usize> {
    let changes = preview(env, rules)?;
    for change in &changes {
        fsx::write_tracked(env, &change.path, change.after.as_deref(), "shared rules")?;
    }
    Ok(changes.len())
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub start: usize,
    pub end: usize,
    pub section: String,
    pub text: String,
    pub bullet: bool,
    pub managed: bool,
}

fn list_marker(line: &str) -> Option<(usize, &str)> {
    let indent = line.len() - line.trim_start().len();
    let rest = &line[indent..];
    for marker in ["- ", "* ", "+ "] {
        if let Some(text) = rest.strip_prefix(marker) {
            return Some((indent, text));
        }
    }
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 {
        if let Some(text) = rest[digits..].strip_prefix(". ") {
            return Some((indent, text));
        }
    }
    None
}

pub fn parse_items(text: &str) -> Vec<Item> {
    let lines: Vec<&str> = text.lines().collect();
    let mut items: Vec<Item> = Vec::new();
    let mut section = String::new();
    let mut managed = false;
    let mut open = false;
    let mut i = 0;
    if lines.first().is_some_and(|l| l.trim_start_matches('\u{feff}') == "---") {
        i = lines.iter().skip(1).position(|l| *l == "---").map_or(0, |p| p + 2);
    }
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed == START || trimmed == OLD_START {
            managed = true;
            open = false;
        } else if trimmed == END || trimmed == OLD_END {
            managed = false;
            open = false;
        } else if trimmed.starts_with("```") {
            let close = lines[i + 1..].iter().position(|l| l.trim().starts_with("```")).map_or(lines.len() - 1, |p| i + 1 + p);
            items.push(Item {
                start: i,
                end: close,
                section: section.clone(),
                text: lines[i..=close].join("\n"),
                bullet: false,
                managed,
            });
            i = close;
            open = false;
        } else if trimmed.is_empty() {
            open = false;
        } else if trimmed.starts_with('#') {
            section = trimmed.trim_start_matches('#').trim().to_string();
            open = false;
        } else if let Some((_, rest)) = list_marker(line) {
            items.push(Item { start: i, end: i, section: section.clone(), text: rest.to_string(), bullet: true, managed });
            open = true;
        } else if open && items.last().is_some_and(|l| !l.bullet || line.starts_with([' ', '\t'])) {
            let last = items.last_mut().expect("checked above");
            last.end = i;
            last.text.push('\n');
            last.text.push_str(trimmed);
        } else {
            items.push(Item { start: i, end: i, section: section.clone(), text: trimmed.to_string(), bullet: false, managed });
            open = true;
        }
        i += 1;
    }
    items
}

#[derive(Deserialize, Clone, Debug)]
pub struct Edit {
    pub path: PathBuf,
    pub start: usize,
    pub end: usize,
    pub expected: String,
    pub replacement: Option<String>,
}

fn apply_edits(text: &str, edits: &[&Edit]) -> Result<String> {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let items = parse_items(text);
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let mut order: Vec<&&Edit> = edits.iter().collect();
    order.sort_by_key(|e| std::cmp::Reverse(e.start));
    for edit in order {
        let item = items
            .iter()
            .find(|i| i.start == edit.start && i.end == edit.end && i.text == edit.expected)
            .ok_or_else(|| anyhow::anyhow!("the file changed; reload and try again"))?;
        if item.managed {
            bail!("this line belongs to the shared rules; change it there");
        }
        let replacement: Vec<String> = match &edit.replacement {
            None => Vec::new(),
            Some(new) => {
                let first = &lines[item.start];
                let prefix = match list_marker(first) {
                    Some((_, rest)) if item.bullet => first[..first.len() - rest.len()].to_string(),
                    _ => String::new(),
                };
                let pad = " ".repeat(prefix.len());
                new.trim()
                    .lines()
                    .enumerate()
                    .map(|(n, l)| format!("{}{l}", if n == 0 { &prefix } else { &pad }))
                    .collect()
            }
        };
        lines.splice(item.start..=item.end, replacement);
    }
    let mut out = lines.join(eol);
    if text.ends_with('\n') {
        out.push_str(eol);
    }
    Ok(out)
}

pub fn edit(env: &Env, projects: &[PathBuf], edits: &[Edit]) -> Result<usize> {
    let mut by_file: std::collections::BTreeMap<&Path, Vec<&Edit>> = Default::default();
    for e in edits {
        by_file.entry(&e.path).or_default().push(e);
    }
    let mut results = Vec::new();
    for (path, edits) in by_file {
        let text = read(env, projects, path)?;
        results.push((path, apply_edits(&text, &edits)?));
    }
    for (path, text) in &results {
        fsx::write_tracked(env, path, Some(text), "memory edit")?;
    }
    Ok(results.len())
}

#[derive(Serialize, Clone, Debug)]
pub struct Document {
    pub agent: AgentId,
    pub path: PathBuf,
    pub label: String,
    pub kind: &'static str,
    pub exists: bool,
    pub title: String,
    pub description: String,
    pub project: Option<String>,
    pub size: u64,
    pub modified: i64,
    pub items: Vec<Item>,
}

#[derive(Serialize, Clone, Debug)]
pub struct AgentSummary {
    pub agent: AgentId,
    pub detected: bool,
    pub servers: Vec<String>,
    pub skills: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Overview {
    pub agents: Vec<AgentSummary>,
    pub documents: Vec<Document>,
}

fn front_value(text: &str, key: &str) -> Option<String> {
    let body = text.trim_start_matches('\u{feff}').strip_prefix("---")?;
    let end = body.find("\n---")?;
    body[..end].lines().find_map(|line| {
        let value = line.trim_start().strip_prefix(key)?.strip_prefix(':')?.trim();
        (!value.is_empty()).then(|| value.trim_matches(['"', '\'']).to_string())
    })
}

fn project_name(dir: &Path) -> String {
    let fallback = file_name(dir);
    let sessions = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    for file in sessions.filter(|p| p.extension().is_some_and(|x| x == "jsonl")).take(3) {
        let Ok(handle) = std::fs::File::open(file) else { continue };
        use std::io::BufRead;
        for line in std::io::BufReader::new(handle).lines().take(40).map_while(Result::ok) {
            let cwd = serde_json::from_str::<serde_json::Value>(&line)
                .ok()
                .and_then(|v| v["cwd"].as_str().map(String::from));
            if let Some(cwd) = cwd {
                return cwd;
            }
        }
    }
    fallback
}

fn skill_names(roots: &[PathBuf]) -> Vec<String> {
    let mut out: Vec<String> = roots
        .iter()
        .flat_map(|r| std::fs::read_dir(r).into_iter().flatten().flatten())
        .filter(|e| e.path().join("SKILL.md").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out.dedup();
    out
}

fn skill_roots(env: &Env, agent: AgentId) -> Vec<PathBuf> {
    let home = &env.home;
    match agent {
        AgentId::ClaudeCode => vec![home.join(".claude/skills")],
        AgentId::Codex => vec![home.join(".agents/skills"), env.codex_home.join("skills")],
        AgentId::Opencode => vec![home.join(".config/opencode/skills")],
        AgentId::Freepi => vec![home.join(".free-pi/agent/skills")],
        AgentId::FreepiDesktop => vec![home.join(".agents/skills")],
        AgentId::Antigravity | AgentId::AntigravityIde => {
            let mut roots = vec![home.join(".gemini/config/skills")];
            for plugin in std::fs::read_dir(home.join(".gemini/config/plugins")).into_iter().flatten().flatten() {
                roots.push(plugin.path().join("skills"));
            }
            roots
        }
    }
}

pub fn overview(env: &Env, projects: &[PathBuf]) -> Overview {
    let agents = AgentId::ALL
        .into_iter()
        .map(|agent| {
            let mut configs = vec![(agent.mcp_path(env), agent.mcp_format())];
            if agent == AgentId::ClaudeCode {
                configs.extend(
                    crate::agents::claude_desktop_dirs(env)
                        .into_iter()
                        .map(|d| (d.join("claude_desktop_config.json"), crate::mcpcfg::Format::McpServers)),
                );
            }
            let mut servers: Vec<String> = configs
                .into_iter()
                .filter_map(|(path, format)| crate::mcpcfg::servers(format, &fsx::read_opt(&path).ok()??).ok())
                .flat_map(|m| m.into_keys())
                .collect();
            servers.sort();
            servers.dedup();
            AgentSummary { agent, detected: agent.detect(env), servers, skills: skill_names(&skill_roots(env, agent)) }
        })
        .collect();
    let mut names: std::collections::HashMap<PathBuf, String> = Default::default();
    let documents = list(env, projects)
        .into_iter()
        .map(|file| {
            let text = if file.exists && file.size < 512_000 {
                fsx::read_opt(&file.path).ok().flatten().unwrap_or_default()
            } else {
                String::new()
            };
            let project = (file.kind == "memory")
                .then(|| file.path.parent().and_then(Path::parent))
                .flatten()
                .map(|dir| names.entry(dir.to_path_buf()).or_insert_with(|| project_name(dir)).clone());
            Document {
                title: front_value(&text, "name").unwrap_or_else(|| file_name(&file.path)),
                description: front_value(&text, "description").unwrap_or_default(),
                items: parse_items(&text),
                project,
                agent: file.agent,
                path: file.path,
                label: file.label,
                kind: file.kind,
                exists: file.exists,
                size: file.size,
                modified: file.modified,
            }
        })
        .collect();
    Overview { agents, documents }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(text: &str, agents: &[AgentId]) -> Rule {
        Rule { id: "1".into(), kind: "dont".into(), text: text.into(), agents: agents.iter().copied().collect() }
    }

    #[test]
    fn block_is_added_replaced_and_removed_without_touching_user_text() {
        let env = crate::paths::temp_env("mem");
        let path = AgentId::ClaudeCode.rules_path(&env);
        fsx::write_atomic(&path, b"# Mine\r\nkeep\r\n").unwrap();
        apply(&env, &[rule("patch binaries", &[AgentId::ClaudeCode])]).unwrap();
        apply(&env, &[rule("run samples", &[AgentId::ClaudeCode])]).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("Do not: run samples") && !text.contains("patch binaries"));
        assert_eq!(text.matches(START).count(), 1);
        apply(&env, &[]).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Mine\r\nkeep\r\n");
    }

    #[test]
    fn warns_before_hiding_claude_rules_from_opencode() {
        let env = crate::paths::temp_env("mem-warn");
        fsx::write_atomic(&AgentId::ClaudeCode.rules_path(&env), b"x").unwrap();
        let changes = preview(&env, &[rule("a", &[AgentId::Opencode])]).unwrap();
        assert_eq!(changes[0].warning, Some("opencode-shadows-claude"));
    }

    #[test]
    fn damaged_markers_are_not_rewritten() {
        assert!(upsert_block(&format!("{END}\n{START}"), Some("b")).is_err());
    }

    #[test]
    fn splits_a_file_into_instructions_and_edits_them_in_place() {
        let env = crate::paths::temp_env("mem-items");
        let path = AgentId::ClaudeCode.rules_path(&env);
        fsx::write_atomic(&path, b"# Style\r\n\r\n- one\r\n  more\r\n- two\r\n\r\nPlain text\r\n```\r\n- not a rule\r\n```\r\n").unwrap();
        let items = parse_items(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(items.len(), 4);
        assert_eq!((items[0].text.as_str(), items[0].section.as_str(), items[0].end), ("one\nmore", "Style", 3));
        let make = |i: &Item, r: Option<&str>| Edit {
            path: path.clone(), start: i.start, end: i.end, expected: i.text.clone(), replacement: r.map(String::from),
        };
        edit(&env, &[], &[make(&items[0], None), make(&items[1], Some("2"))]).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("- 2\r\n") && !text.contains("one") && text.contains("- not a rule"));
        assert!(edit(&env, &[], &[make(&items[0], None)]).is_err());
        assert_eq!(overview(&env, &[]).documents[0].items.len(), 3);
    }

    #[test]
    fn unknown_paths_are_rejected() {
        let env = crate::paths::temp_env("mem-guard");
        assert!(write(&env, &[], &env.home.join("other.txt"), "x").is_err());
    }
}
