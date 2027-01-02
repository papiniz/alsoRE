use crate::agents::AgentId;
use crate::catalog::{McpItem, SkillItem};
use crate::gateway::{self, GatewayConfig, Route};
use crate::mcpcfg::{self, McpSpec};
use crate::{fsx, Env};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const PLUGIN_NAME: &str = "alsore";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Record {
    #[serde(default)]
    pub files: Vec<PathBuf>,
    #[serde(default)]
    pub server: Option<String>,
    #[serde(default)]
    pub route: Option<String>,
}

pub type Manifest = BTreeMap<String, Record>;

fn manifest_path(env: &Env) -> PathBuf {
    env.data.join("installed.json")
}

pub fn manifest(env: &Env) -> Result<Manifest> {
    fsx::read_json(&manifest_path(env))
}

fn save(env: &Env, manifest: &Manifest) -> Result<()> {
    fsx::write_json(&manifest_path(env), manifest)
}

fn key(agent: AgentId, kind: &str, id: &str) -> String {
    format!("{}|{kind}|{id}", agent.key())
}

fn agent_of(key: &str) -> Option<AgentId> {
    AgentId::parse(key.split('|').next()?)
}

fn owns_server(env: &Env, manifest: &Manifest, agent: AgentId, name: &str) -> bool {
    let path = agent.mcp_path(env);
    manifest
        .iter()
        .any(|(k, r)| r.server.as_deref() == Some(name) && agent_of(k).is_some_and(|a| a.mcp_path(env) == path))
}

fn write_server(env: &Env, manifest: &Manifest, agent: AgentId, name: &str, spec: &McpSpec) -> Result<()> {
    let path = agent.mcp_path(env);
    let format = agent.mcp_format();
    let text = fsx::read_opt(&path)?;
    if let Some(existing) = text.as_deref().map(|t| mcpcfg::get_server(format, t, name)).transpose()?.flatten() {
        if &existing == spec {
            return Ok(());
        }
        if !owns_server(env, manifest, agent, name) {
            bail!("conflict:{name}");
        }
    }
    let new = mcpcfg::set_server(format, text.as_deref(), name, spec)?;
    fsx::write_tracked(env, &path, Some(&new), &format!("MCP {name}"))?;
    Ok(())
}

fn drop_server_if_unused(env: &Env, manifest: &Manifest, agent: AgentId, name: &str) -> Result<()> {
    if owns_server(env, manifest, agent, name) {
        return Ok(());
    }
    let path = agent.mcp_path(env);
    let Some(text) = fsx::read_opt(&path)? else { return Ok(()) };
    if let Some(new) = mcpcfg::remove_server(agent.mcp_format(), &text, name)? {
        fsx::write_tracked(env, &path, Some(&new), &format!("remove MCP {name}"))?;
    }
    Ok(())
}

fn gateway_spec(agent: AgentId, exe: &Path) -> McpSpec {
    McpSpec {
        command: exe.to_string_lossy().into_owned(),
        args: vec!["--agent".into(), gateway::group(agent).key().into()],
        env: BTreeMap::new(),
    }
}

pub fn install_mcp(
    env: &Env,
    item: &McpItem,
    agent: AgentId,
    gateway_exe: Option<&Path>,
    values: &BTreeMap<String, String>,
) -> Result<()> {
    let spec = item.resolve(values)?;
    remove_mcp(env, &item.id, agent)?;
    let mut manifest = manifest(env)?;
    let record = match gateway_exe {
        Some(exe) => {
            write_server(env, &manifest, agent, gateway::SERVER_NAME, &gateway_spec(agent, exe))?;
            let mut config = GatewayConfig::load(env)?;
            let route = config.servers.entry(item.id.clone()).or_insert_with(Route::default);
            route.spec = spec;
            route.cacheable = item.cacheable;
            route.agents.insert(agent);
            config.save(env)?;
            Record { files: Vec::new(), server: Some(gateway::SERVER_NAME.into()), route: Some(item.id.clone()) }
        }
        None => {
            write_server(env, &manifest, agent, &item.id, &spec)?;
            Record { files: Vec::new(), server: Some(item.id.clone()), route: None }
        }
    };
    manifest.insert(key(agent, "mcp", &item.id), record);
    save(env, &manifest)
}

pub fn remove_mcp(env: &Env, id: &str, agent: AgentId) -> Result<()> {
    let mut manifest = manifest(env)?;
    let Some(record) = manifest.remove(&key(agent, "mcp", id)) else { return Ok(()) };
    if let Some(route) = &record.route {
        let mut config = GatewayConfig::load(env)?;
        if let Some(r) = config.servers.get_mut(route) {
            r.agents.remove(&agent);
            if r.agents.is_empty() {
                config.servers.remove(route);
            }
        }
        config.save(env)?;
    }
    if let Some(server) = &record.server {
        drop_server_if_unused(env, &manifest, agent, server)?;
    }
    save(env, &manifest)
}

fn skill_files(env: &Env, agent: AgentId, skill: &SkillItem, plugin: bool) -> Vec<(PathBuf, String)> {
    let main = || skill.files.iter().find(|(p, _)| p == "SKILL.md").map(|f| f.1.clone());
    let under = |root: PathBuf| -> Vec<(PathBuf, String)> {
        skill.files.iter().map(|(rel, text)| (root.join(&skill.id).join(rel), text.clone())).collect()
    };
    match agent {
        AgentId::ClaudeCode => under(env.home.join(".claude/skills")),
        AgentId::Codex => under(env.home.join(".agents/skills")),
        AgentId::Opencode if skill.kind == "command" => main()
            .map(|text| {
                let path = env.home.join(".config/opencode/commands").join(format!("{}.md", skill.id));
                vec![(path, text)]
            })
            .unwrap_or_default(),
        AgentId::Opencode => under(env.home.join(".config/opencode/skills")),
        AgentId::Freepi if skill.kind == "command" => main()
            .map(|text| {
                let path = env.home.join(".free-pi/agent/prompts").join(format!("{}.md", skill.id));
                vec![(path, text)]
            })
            .unwrap_or_default(),
        AgentId::Freepi => under(env.home.join(".free-pi/agent/skills")),
        AgentId::FreepiDesktop => under(env.home.join(".agents/skills")),
        AgentId::Antigravity | AgentId::AntigravityIde if plugin => {
            let root = env.home.join(".gemini/config/plugins").join(PLUGIN_NAME);
            let mut files = under(root.join("skills"));
            let manifest = serde_json::json!({
                "name": PLUGIN_NAME,
                "version": env!("CARGO_PKG_VERSION"),
                "description": "Reverse engineering commands"
            });
            files.push((root.join("plugin.json"), format!("{manifest:#}\n")));
            files
        }
        AgentId::Antigravity | AgentId::AntigravityIde => under(env.home.join(".gemini/config/skills")),
    }
}

fn referenced(manifest: &Manifest, file: &Path) -> bool {
    manifest.values().any(|r| r.files.iter().any(|f| f == file))
}

fn blocked(manifest: &Manifest, path: &Path, text: &str) -> Result<bool> {
    Ok(!referenced(manifest, path) && fsx::read_opt(path)?.is_some_and(|old| old.replace("\r\n", "\n") != text))
}

fn write_files(env: &Env, files: &[(PathBuf, String)], reason: &str) -> Result<()> {
    for (path, text) in files {
        fsx::write_tracked(env, path, Some(text), reason)?;
    }
    Ok(())
}

fn delete_files(env: &Env, manifest: &Manifest, files: &[PathBuf], reason: &str) -> Result<()> {
    for file in files {
        if referenced(manifest, file) || !file.exists() {
            continue;
        }
        fsx::write_tracked(env, file, None, reason)?;
        let mut dir = file.parent();
        while let Some(d) = dir {
            let shared = matches!(d.file_name().and_then(|n| n.to_str()), Some("skills" | "commands" | "plugins"))
                && d.parent().and_then(|p| p.file_name()).is_none_or(|n| n != PLUGIN_NAME);
            if shared || std::fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
    }
    Ok(())
}

pub fn install_skill(env: &Env, skill: &SkillItem, agent: AgentId) -> Result<()> {
    remove_skill(env, &skill.id, agent)?;
    let mut manifest = manifest(env)?;
    let files = skill_files(env, agent, skill, false);
    for (path, text) in &files {
        if blocked(&manifest, path, text)? {
            bail!("conflict:{}", path.display());
        }
    }
    write_files(env, &files, &format!("skill {}", skill.id))?;
    manifest.insert(
        key(agent, "skill", &skill.id),
        Record { files: files.into_iter().map(|f| f.0).collect(), ..Record::default() },
    );
    save(env, &manifest)
}

pub fn remove_skill(env: &Env, id: &str, agent: AgentId) -> Result<()> {
    let mut manifest = manifest(env)?;
    let Some(record) = manifest.remove(&key(agent, "skill", id)) else { return Ok(()) };
    delete_files(env, &manifest, &record.files, &format!("remove skill {id}"))?;
    save(env, &manifest)
}

pub fn install_plugin(env: &Env, skills: &[SkillItem], agent: AgentId, gateway_exe: &Path) -> Result<Vec<String>> {
    remove_plugin(env, agent)?;
    let mut manifest = manifest(env)?;
    write_server(env, &manifest, agent, gateway::SERVER_NAME, &gateway_spec(agent, gateway_exe))?;
    let mut record = Record { server: Some(gateway::SERVER_NAME.into()), ..Record::default() };
    let mut skipped = Vec::new();
    for skill in skills.iter().filter(|s| s.kind == "command") {
        let files = skill_files(env, agent, skill, true);
        let mut conflict = false;
        for (path, text) in &files {
            conflict |= path.file_name().is_some_and(|n| n != "plugin.json") && blocked(&manifest, path, text)?;
        }
        if conflict {
            skipped.push(skill.id.clone());
            continue;
        }
        write_files(env, &files, "plugin")?;
        for (path, _) in files {
            if !record.files.contains(&path) {
                record.files.push(path);
            }
        }
    }
    manifest.insert(key(agent, "plugin", PLUGIN_NAME), record);
    save(env, &manifest)?;
    Ok(skipped)
}

pub fn remove_plugin(env: &Env, agent: AgentId) -> Result<()> {
    let mut manifest = manifest(env)?;
    let Some(record) = manifest.remove(&key(agent, "plugin", PLUGIN_NAME)) else { return Ok(()) };
    delete_files(env, &manifest, &record.files, "remove plugin")?;
    if let Some(server) = &record.server {
        drop_server_if_unused(env, &manifest, agent, server)?;
    }
    save(env, &manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    fn item() -> McpItem {
        serde_json::from_str(r#"{"id":"tool","name":"Tool","command":"x","args":["a"]}"#).unwrap()
    }

    #[test]
    fn direct_mcp_round_trip_keeps_user_servers() {
        let env = crate::paths::temp_env("inst-direct");
        let path = AgentId::ClaudeCode.mcp_path(&env);
        std::fs::write(&path, "{\"mcpServers\":{\"mine\":{\"command\":\"m\"}}}").unwrap();
        install_mcp(&env, &item(), AgentId::ClaudeCode, None, &BTreeMap::new()).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"tool\""));
        remove_mcp(&env, "tool", AgentId::ClaudeCode).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"mine\"") && !text.contains("\"tool\""));
    }

    #[test]
    fn a_server_the_user_configured_is_not_overwritten() {
        let env = crate::paths::temp_env("inst-conflict");
        let path = AgentId::ClaudeCode.mcp_path(&env);
        std::fs::write(&path, "{\"mcpServers\":{\"tool\":{\"command\":\"theirs\"}}}").unwrap();
        let err = install_mcp(&env, &item(), AgentId::ClaudeCode, None, &BTreeMap::new()).unwrap_err();
        assert!(err.to_string().starts_with("conflict:"));
        assert!(std::fs::read_to_string(&path).unwrap().contains("theirs"));
    }

    #[test]
    fn shared_gateway_entry_lives_until_the_last_user_leaves() {
        let env = crate::paths::temp_env("inst-gw");
        let exe = env.home.join("compact-mcp.exe");
        let path = AgentId::Antigravity.mcp_path(&env);
        for agent in [AgentId::Antigravity, AgentId::AntigravityIde] {
            install_mcp(&env, &item(), agent, Some(&exe), &BTreeMap::new()).unwrap();
        }
        remove_mcp(&env, "tool", AgentId::Antigravity).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains(gateway::SERVER_NAME));
        assert_eq!(GatewayConfig::load(&env).unwrap().servers["tool"].agents.len(), 1);
        remove_mcp(&env, "tool", AgentId::AntigravityIde).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains(gateway::SERVER_NAME));
        assert!(GatewayConfig::load(&env).unwrap().servers.is_empty());
    }

    #[test]
    fn plugin_installs_and_removes_without_touching_user_files() {
        let env = crate::paths::temp_env("inst-plugin");
        let exe = env.home.join("compact-mcp.exe");
        let skills = catalog::skills(&env).unwrap();
        let theirs = env.home.join(".claude/skills/triage/SKILL.md");
        fsx::write_atomic(&theirs, b"their own triage").unwrap();
        let skipped = install_plugin(&env, &skills, AgentId::ClaudeCode, &exe).unwrap();
        assert_eq!(skipped, vec!["triage".to_string()]);
        let ours = env.home.join(".claude/skills/strings/SKILL.md");
        assert!(ours.exists());
        remove_plugin(&env, AgentId::ClaudeCode).unwrap();
        assert!(!ours.exists());
        assert!(env.home.join(".claude/skills").is_dir());
        assert_eq!(std::fs::read_to_string(theirs).unwrap(), "their own triage");
    }

    #[test]
    fn freepi_plugin_writes_commands_as_prompt_templates() {
        let env = crate::paths::temp_env("inst-freepi");
        let exe = env.home.join("compact-mcp.exe");
        let skills = catalog::skills(&env).unwrap();
        install_plugin(&env, &skills, AgentId::Freepi, &exe).unwrap();
        let prompt = env.home.join(".free-pi/agent/prompts/triage.md");
        assert!(prompt.exists());
        let mcp = env.home.join(".free-pi/agent/mcp.json");
        assert!(std::fs::read_to_string(&mcp).unwrap().contains("re-gateway"));
        remove_plugin(&env, AgentId::Freepi).unwrap();
        assert!(!prompt.exists());
        assert!(!std::fs::read_to_string(&mcp).unwrap().contains("re-gateway"));
    }

    #[test]
    fn freepi_desktop_plugin_writes_cordis_rows_and_shared_skills() {
        let env = crate::paths::temp_env("inst-freepi-desktop");
        let exe = env.home.join("compact-mcp.exe");
        let skills = catalog::skills(&env).unwrap();
        install_plugin(&env, &skills, AgentId::FreepiDesktop, &exe).unwrap();
        let patch = env.home.join(".dsh/profiles/desktop/cordis.patch.yml");
        let text = std::fs::read_to_string(&patch).unwrap();
        assert!(text.contains("@deepseek-ai/dsh-mcp-client"));
        assert!(text.contains("serverName: re-gateway"));
        assert!(env.home.join(".agents/skills/triage/SKILL.md").exists());
        remove_plugin(&env, AgentId::FreepiDesktop).unwrap();
        assert!(!std::fs::read_to_string(&patch).unwrap().contains("re-gateway"));
        assert!(!env.home.join(".agents/skills/triage/SKILL.md").exists());
    }

    #[test]
    fn antigravity_plugin_has_a_manifest_and_cleans_up() {
        let env = crate::paths::temp_env("inst-agy");
        let exe = env.home.join("compact-mcp.exe");
        let skills = catalog::skills(&env).unwrap();
        let root = env.home.join(".gemini/config/plugins/alsore");
        install_plugin(&env, &skills, AgentId::Antigravity, &exe).unwrap();
        install_plugin(&env, &skills, AgentId::AntigravityIde, &exe).unwrap();
        assert!(root.join("plugin.json").exists());
        remove_plugin(&env, AgentId::Antigravity).unwrap();
        assert!(root.join("plugin.json").exists());
        remove_plugin(&env, AgentId::AntigravityIde).unwrap();
        assert!(!root.exists());
    }
}
