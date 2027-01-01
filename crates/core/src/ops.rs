use crate::agents::AgentId;
use crate::catalog::{self, SkillItem};
use crate::settings::Settings;
use crate::{fsx, github, installer, quota, sources, Env};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub fn gateway_exe(env: &Env) -> Result<PathBuf> {
    let source = std::env::current_exe()?.parent().context("no program folder")?.join("compact-mcp.exe");
    let target = env.data.join("bin").join("compact-mcp.exe");
    if !source.exists() {
        if target.exists() {
            return Ok(target);
        }
        bail!("the gateway program is missing from this installation");
    }
    if source == target {
        return Ok(target);
    }
    let new = std::fs::read(&source)?;
    if std::fs::read(&target).ok().as_deref() != Some(new.as_slice()) {
        std::fs::create_dir_all(env.data.join("bin"))?;
        if target.exists() {
            let old = target.with_extension("old");
            let _ = std::fs::remove_file(&old);
            std::fs::rename(&target, old)?;
        }
        std::fs::write(&target, new)?;
    }
    Ok(target)
}

pub fn placeholders(env: &Env) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    let settings = Settings::load(env).unwrap_or_default();
    let ghidra = settings
        .tool_dirs
        .get("ghidra")
        .cloned()
        .or_else(|| github::find_ghidra(&settings.tools_dir(env)))
        .or_else(|| std::env::var_os("GHIDRA_INSTALL_DIR").map(PathBuf::from));
    if let Some(dir) = ghidra {
        values.insert("GHIDRA_INSTALL_DIR".into(), dir.to_string_lossy().into_owned());
    }
    let ida = env.home.join("AppData/Roaming/Hex-Rays/IDA Pro/plugins/ida-mcp");
    if ida.is_dir() {
        values.insert("IDA_MCP_DIR".into(), ida.to_string_lossy().into_owned());
    }
    values
}

pub fn installed_for(manifest: &installer::Manifest, kind: &str, id: &str) -> (Vec<AgentId>, bool) {
    let mut agents = Vec::new();
    let mut through_gateway = false;
    for agent in AgentId::ALL {
        if let Some(record) = manifest.get(&format!("{}|{kind}|{id}", agent.key())) {
            agents.push(agent);
            through_gateway |= record.route.is_some();
        }
    }
    (agents, through_gateway)
}

pub fn pool_list(env: &Env) -> Result<Value> {
    let manifest = installer::manifest(env)?;
    let values = placeholders(env);
    let mcp: Vec<Value> = catalog::mcp(env)?
        .into_iter()
        .map(|item| {
            let (installed, through_gateway) = installed_for(&manifest, "mcp", &item.id);
            let mut all = values.clone();
            all.extend(item.ask.iter().map(|k| (k.clone(), "x".to_string())));
            let missing = (!item.manual)
                .then(|| item.resolve(&all).err())
                .flatten()
                .and_then(|e| e.to_string().strip_prefix("missing:").map(String::from));
            let mut value = json!(item);
            value["installed"] = json!(installed);
            value["throughGateway"] = json!(through_gateway);
            value["missing"] = json!(missing);
            value
        })
        .collect();
    let skills: Vec<Value> = catalog::skills(env)?
        .into_iter()
        .map(|item| {
            let (installed, _) = installed_for(&manifest, "skill", &item.id);
            let mut value = json!(item);
            value["installed"] = json!(installed);
            value
        })
        .collect();
    Ok(json!({ "mcp": mcp, "skills": skills }))
}

#[derive(Serialize, Deserialize)]
pub struct Outcome {
    pub agent: AgentId,
    pub error: Option<String>,
    pub skipped: Vec<String>,
}

pub fn outcome(agent: AgentId, result: Result<Vec<String>>) -> Outcome {
    match result {
        Ok(skipped) => Outcome { agent, error: None, skipped },
        Err(e) => Outcome { agent, error: Some(format!("{e:#}")), skipped: Vec::new() },
    }
}

pub fn find_skill(env: &Env, id: &str) -> Result<SkillItem> {
    catalog::skills(env)?.into_iter().find(|s| s.id == id).context("unknown skill")
}

pub async fn pool_install(
    env: &Env,
    kind: &str,
    id: &str,
    agents: &[AgentId],
    through_gateway: bool,
    values: &BTreeMap<String, String>,
) -> Result<Vec<Outcome>> {
    let mut out = Vec::new();
    if kind == "mcp" {
        let item = catalog::mcp(env)?.into_iter().find(|m| m.id == id).context("unknown server")?;
        let exe = if through_gateway { Some(gateway_exe(env)?) } else { None };
        let mut all = placeholders(env);
        for (key, value) in values {
            if item.ask.contains(key) && !value.trim().is_empty() {
                all.insert(key.clone(), value.trim().to_string());
            }
        }
        for &agent in agents {
            let result = installer::install_mcp(env, &item, agent, exe.as_deref(), &all);
            out.push(outcome(agent, result.map(|()| Vec::new())));
        }
    } else {
        let mut skill = find_skill(env, id)?;
        sources::load_skill(env, &mut skill).await?;
        for &agent in agents {
            out.push(outcome(agent, installer::install_skill(env, &skill, agent).map(|()| Vec::new())));
        }
    }
    Ok(out)
}

pub fn pool_remove(env: &Env, kind: &str, id: &str, agents: &[AgentId]) -> Vec<Outcome> {
    agents
        .iter()
        .map(|&agent| {
            let result = if kind == "mcp" {
                installer::remove_mcp(env, id, agent)
            } else {
                installer::remove_skill(env, id, agent)
            };
            outcome(agent, result.map(|()| Vec::new()))
        })
        .collect()
}

pub fn plugin_status(env: &Env) -> Result<Vec<Value>> {
    let manifest = installer::manifest(env)?;
    let (installed, _) = installed_for(&manifest, "plugin", "alsore");
    Ok(crate::agents::list(env)
        .into_iter()
        .map(|a| json!({ "agent": a.id, "name": a.name, "detected": a.installed, "installed": installed.contains(&a.id) }))
        .collect())
}

pub fn plugin_install(env: &Env, agent: AgentId) -> Outcome {
    let result = gateway_exe(env).and_then(|exe| installer::install_plugin(env, &catalog::skills(env)?, agent, &exe));
    outcome(agent, result)
}

pub fn plugin_remove(env: &Env, agent: AgentId) -> Outcome {
    outcome(agent, installer::remove_plugin(env, agent).map(|()| Vec::new()))
}

pub async fn quota_all(env: &Env) -> Result<Vec<quota::AgentQuota>> {
    let live = Settings::load(env)?.live_quota;
    let reader = env.clone();
    let mut all = tokio::task::spawn_blocking(move || {
        [AgentId::ClaudeCode, AgentId::Codex, AgentId::Opencode, AgentId::Antigravity]
            .into_iter()
            .map(|a| quota::local(&reader, a))
            .collect::<Vec<_>>()
    })
    .await?;
    for entry in &mut all {
        if live.contains(entry.agent.key()) {
            quota::add_live(env, entry).await;
        }
    }
    let _ = fsx::write_json(&env.data.join("quota.json"), &all);
    Ok(all)
}

pub fn memory_path(env: &Env, path: &str) -> Result<PathBuf> {
    let projects = Settings::load(env)?.project_dirs;
    let path = Path::new(path);
    crate::memory::read(env, &projects, path)?;
    Ok(path.to_path_buf())
}
