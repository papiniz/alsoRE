use crate::mcpcfg::McpSpec;
use crate::{fsx, Env};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub type Text = BTreeMap<String, String>;

const APPS: &str = include_str!("../../../catalog/apps.json");
const MCP: &str = include_str!("../../../catalog/mcp.json");
const SKILLS: &str = include_str!("../../../catalog/skills.json");
const SKILL_INDEX: &str = include_str!("../../../catalog/skill-index.json");

macro_rules! skill {
    ($id:literal) => {
        ($id, include_str!(concat!("../../../plugins/shared/skills/", $id, "/SKILL.md")))
    };
}

const SKILL_BODIES: &[(&str, &str)] = &[
    skill!("triage"),
    skill!("analyze-func"),
    skill!("strings"),
    skill!("unpack-check"),
    skill!("rename-pass"),
    skill!("re-report"),
    skill!("dotnet-re"),
    skill!("apk-re"),
    skill!("firmware-re"),
    skill!("crackme-solve"),
];

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GithubSource {
    pub repo: String,
    pub asset_prefix: String,
    pub asset_suffix: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AppItem {
    pub id: String,
    pub name: String,
    pub category: String,
    #[serde(default)]
    pub winget: Option<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub github: Option<GithubSource>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub description: Text,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub depends: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct McpItem {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Text,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub version: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub cacheable: bool,
    #[serde(default)]
    pub custom: bool,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub manual: bool,
    #[serde(default)]
    pub ask: Vec<String>,
}

fn unsafe_for_cmd(text: &str) -> bool {
    text.contains(['&', '|', '<', '>', '^', '%', '"', '\r', '\n'])
}

impl McpItem {
    pub fn resolve(&self, values: &BTreeMap<String, String>) -> Result<McpSpec> {
        let fill = |text: &str| -> Result<String> {
            let mut out = text.to_string();
            for (key, value) in values {
                out = out.replace(&format!("{{{key}}}"), value);
            }
            if let Some(start) = out.find("{") {
                let rest = &out[start + 1..];
                if let Some(end) = rest.find('}') {
                    let name = &rest[..end];
                    if !name.is_empty() && name.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
                        bail!("missing:{name}");
                    }
                }
            }
            Ok(out)
        };
        if self.manual {
            bail!("this server has to be set up by hand");
        }
        let spec = McpSpec {
            command: fill(&self.command)?,
            args: self.args.iter().map(|a| fill(a)).collect::<Result<_>>()?,
            env: self
                .env
                .iter()
                .map(|(k, v)| Ok((k.clone(), fill(v)?)))
                .collect::<Result<_>>()?,
        };
        if spec.command.eq_ignore_ascii_case("cmd") && spec.args.iter().any(|a| unsafe_for_cmd(a)) {
            bail!("a value contains characters that are not allowed in a command");
        }
        Ok(spec)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Remote {
    pub repo: String,
    pub commit: String,
    pub path: String,
    pub license: String,
}

#[derive(Deserialize)]
struct Index {
    repos: Vec<IndexRepo>,
    skills: Vec<(String, usize, String, String, String)>,
}

#[derive(Deserialize)]
struct IndexRepo {
    repo: String,
    commit: String,
    license: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SkillItem {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub description: Text,
    #[serde(default)]
    pub custom: bool,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub remote: Option<Remote>,
    #[serde(skip_serializing, default)]
    pub files: Vec<(String, String)>,
}

fn merge<T: serde::de::DeserializeOwned>(
    builtin: &str,
    remote: &Path,
    id: impl Fn(&T) -> &str,
) -> Result<Vec<T>> {
    let mut items: Vec<T> = serde_json::from_str(builtin)?;
    let extra: Vec<T> = fsx::read_json(remote).unwrap_or_default();
    for item in extra {
        match items.iter().position(|i| id(i) == id(&item)) {
            Some(at) => items[at] = item,
            None => items.push(item),
        }
    }
    Ok(items)
}

pub fn apps(env: &Env) -> Result<Vec<AppItem>> {
    merge(APPS, &env.data.join("catalog/apps.json"), |a: &AppItem| &a.id)
}

fn custom_mcp_path(env: &Env) -> std::path::PathBuf {
    env.data.join("custom-mcp.json")
}

pub fn mcp(env: &Env) -> Result<Vec<McpItem>> {
    let mut items = merge(MCP, &env.data.join("catalog/mcp.json"), |m: &McpItem| &m.id)?;
    let custom: Vec<McpItem> = fsx::read_json(&custom_mcp_path(env))?;
    items.extend(custom);
    Ok(items)
}

pub fn save_override(env: &Env, item: &McpItem) -> Result<()> {
    let path = env.data.join(if item.custom { "custom-mcp.json" } else { "catalog/mcp.json" });
    let mut items: Vec<McpItem> = fsx::read_json(&path)?;
    items.retain(|m| m.id != item.id);
    items.push(item.clone());
    fsx::write_json(&path, &items)
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

pub fn add_custom_mcp(env: &Env, mut item: McpItem) -> Result<()> {
    if !valid_id(&item.id) {
        bail!("use lowercase letters, digits and dashes for the id");
    }
    if item.command.trim().is_empty() {
        bail!("command is empty");
    }
    if mcp(env)?.iter().any(|m| m.id == item.id) {
        bail!("an entry with this id already exists");
    }
    item.custom = true;
    let mut custom: Vec<McpItem> = fsx::read_json(&custom_mcp_path(env))?;
    custom.push(item);
    fsx::write_json(&custom_mcp_path(env), &custom)
}

pub fn delete_custom_mcp(env: &Env, id: &str) -> Result<()> {
    let mut custom: Vec<McpItem> = fsx::read_json(&custom_mcp_path(env))?;
    custom.retain(|m| m.id != id);
    fsx::write_json(&custom_mcp_path(env), &custom)
}

fn frontmatter_value(text: &str, key: &str) -> Option<String> {
    let body = text.trim_start_matches('\u{feff}').strip_prefix("---")?;
    let end = body.find("\n---")?;
    body[..end].lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix(':')?.trim();
        Some(value.trim_matches(['"', '\'']).to_string())
    })
}

fn read_skill_dir(root: &Path, dir: &Path, depth: u8, out: &mut Vec<(String, String)>) -> Result<()> {
    if depth > 4 {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            read_skill_dir(root, &path, depth + 1, out)?;
        } else if kind.is_file() && entry.metadata()?.len() < 1_000_000 {
            if let Ok(text) = std::fs::read_to_string(&path) {
                let rel = path.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
                out.push((rel, text));
            }
        }
        if out.len() > 200 {
            bail!("the skill folder has too many files");
        }
    }
    Ok(())
}

pub fn skills(env: &Env) -> Result<Vec<SkillItem>> {
    let mut items: Vec<SkillItem> = serde_json::from_str(SKILLS)?;
    for item in &mut items {
        let body = SKILL_BODIES
            .iter()
            .find(|(id, _)| *id == item.id)
            .with_context(|| format!("no body for skill {}", item.id))?;
        item.files = vec![("SKILL.md".into(), body.1.replace("\r\n", "\n"))];
        if item.category.is_empty() {
            item.category = "reversing".into();
        }
    }
    if let Ok(entries) = std::fs::read_dir(env.data.join("skills")) {
        for entry in entries.flatten() {
            let id = entry.file_name().to_string_lossy().into_owned();
            if !valid_id(&id) || items.iter().any(|i| i.id == id) {
                continue;
            }
            let mut files = Vec::new();
            read_skill_dir(&entry.path(), &entry.path(), 0, &mut files)?;
            let Some((_, main)) = files.iter().find(|(p, _)| p == "SKILL.md") else {
                continue;
            };
            let text = frontmatter_value(main, "description").unwrap_or_default();
            items.push(SkillItem {
                id,
                kind: "skill".into(),
                description: Text::from([("en".into(), text)]),
                custom: true,
                category: "custom".into(),
                remote: None,
                files,
            });
        }
    }
    let index: Index = serde_json::from_str(SKILL_INDEX)?;
    for (id, repo, path, category, description) in index.skills {
        if items.iter().any(|i| i.id == id) {
            continue;
        }
        let repo = index.repos.get(repo).context("damaged skill index")?;
        items.push(SkillItem {
            id,
            kind: "skill".into(),
            description: Text::from([("en".into(), description)]),
            custom: false,
            category,
            remote: Some(Remote {
                repo: repo.repo.clone(),
                commit: repo.commit.clone(),
                path,
                license: repo.license.clone(),
            }),
            files: Vec::new(),
        });
    }
    Ok(items)
}

pub fn add_custom_skill(env: &Env, folder: &Path) -> Result<String> {
    let main = fsx::read_opt(&folder.join("SKILL.md"))?.context("the folder has no SKILL.md")?;
    let raw = frontmatter_value(&main, "name")
        .or_else(|| folder.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let id: String = raw
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    if !valid_id(&id) {
        bail!("the skill name cannot be used as a folder name");
    }
    if skills(env)?.iter().any(|s| s.id == id) {
        bail!("a skill with this name already exists");
    }
    let mut files = Vec::new();
    read_skill_dir(folder, folder, 0, &mut files)?;
    for (rel, text) in files {
        fsx::write_atomic(&env.data.join("skills").join(&id).join(rel), text.as_bytes())?;
    }
    Ok(id)
}

pub fn delete_custom_skill(env: &Env, id: &str) -> Result<()> {
    if !valid_id(id) {
        bail!("invalid id");
    }
    let dir = env.data.join("skills").join(id);
    if dir.is_dir() {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}

pub async fn update_from(env: &Env, repo: &str) -> Result<()> {
    if repo.is_empty() {
        bail!("not-configured");
    }
    let client = reqwest::Client::new();
    let mut downloaded = Vec::new();
    for name in ["apps.json", "mcp.json"] {
        let url = format!("https://raw.githubusercontent.com/{repo}/main/catalog/{name}");
        let text = client.get(url).send().await?.error_for_status()?.text().await?;
        if name == "apps.json" {
            serde_json::from_str::<Vec<AppItem>>(&text).context("apps.json is malformed")?;
        } else {
            serde_json::from_str::<Vec<McpItem>>(&text).context("mcp.json is malformed")?;
        }
        downloaded.push((name, text));
    }
    for (name, text) in downloaded {
        fsx::write_atomic(&env.data.join("catalog").join(name), text.as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_is_complete() {
        let env = crate::paths::temp_env("catalog");
        let apps = apps(&env).unwrap();
        for app in &apps {
            assert!(app.winget.is_some() || app.github.is_some() || app.tag.as_deref() == Some("paid"), "{}", app.id);
            for dep in &app.depends {
                assert!(apps.iter().any(|a| &a.id == dep), "unknown dependency {dep}");
            }
        }
        for item in mcp(&env).unwrap() {
            assert!(valid_id(&item.id));
            for lang in ["tr", "en"] {
                assert!(item.description.contains_key(lang), "{} lacks {lang}", item.id);
            }
        }
        let skills = skills(&env).unwrap();
        assert!(skills.len() > 1000);
        for skill in skills.iter().filter(|s| s.remote.is_none()) {
            assert!(frontmatter_value(&skill.files[0].1, "description").is_some(), "{}", skill.id);
        }
    }

    #[test]
    fn values_cannot_smuggle_commands_through_cmd() {
        let item: McpItem = serde_json::from_str(r#"{"id":"a","name":"A","command":"cmd","args":["/c","npx","{URL}"]}"#).unwrap();
        let bad = BTreeMap::from([("URL".to_string(), "https://x&calc".to_string())]);
        assert!(item.resolve(&bad).is_err());
        let good = BTreeMap::from([("URL".to_string(), "C:/Program Files (x86)/y".to_string())]);
        assert!(item.resolve(&good).is_ok());
    }

    #[test]
    fn placeholders_must_be_resolved() {
        let item: McpItem = serde_json::from_str(
            r#"{"id":"a","name":"A","command":"x","args":["--dir","{GHIDRA_INSTALL_DIR}"]}"#,
        )
        .unwrap();
        assert!(item.resolve(&BTreeMap::new()).unwrap_err().to_string().contains("GHIDRA_INSTALL_DIR"));
        let values = BTreeMap::from([("GHIDRA_INSTALL_DIR".to_string(), "C:/g".to_string())]);
        assert_eq!(item.resolve(&values).unwrap().args[1], "C:/g");
    }
}
