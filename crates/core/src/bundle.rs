use crate::agents::AgentId;
use crate::catalog::{self, AppItem, McpItem, Text};
use crate::settings::Settings;
use crate::{github, hf, installer, memory, ops, proc, store, toolplugins, Env};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const KITS: &str = include_str!("../../../catalog/kits.json");

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Kit {
    pub id: String,
    pub name: Text,
    pub description: Text,
    pub apps: Vec<String>,
    pub plugins: Vec<String>,
    pub mcp: Vec<String>,
    pub skills: Vec<String>,
}

pub fn kits() -> Result<Vec<Kit>> {
    Ok(serde_json::from_str(KITS)?)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub id: String,
    pub agents: Vec<AgentId>,
    #[serde(default = "yes")]
    pub through_gateway: bool,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Selection {
    pub apps: Vec<String>,
    pub plugins: Vec<String>,
    pub mcp: Vec<Pick>,
    pub skills: Vec<Pick>,
}

pub type Log = Arc<dyn Fn(String) + Send + Sync>;

pub async fn install_app(
    env: &Env,
    item: &AppItem,
    cancel: Arc<AtomicBool>,
    log: Log,
    progress: Arc<dyn Fn(u64, u64) + Send + Sync>,
) -> Result<()> {
    let winget = |id: String| {
        let (cancel, log) = (cancel.clone(), log.clone());
        async move {
            let args = store::install_args(&id);
            log(format!("winget {}", args.join(" ")));
            let sink = log.clone();
            let code = proc::run_streaming("winget", &args, cancel, move |line| sink(line.to_string())).await?;
            if code != 0 {
                bail!("winget exited with code {code:#010x}");
            }
            anyhow::Ok(())
        }
    };
    match (&item.winget, &item.github) {
        (Some(id), _) => winget(id.clone()).await,
        (None, Some(source)) => {
            for dep in &item.depends {
                let dep = catalog::apps(env)?.into_iter().find(|a| &a.id == dep).context("unknown dependency")?;
                if let Some(id) = dep.winget {
                    if !store::installed(env).await?.contains(&id) {
                        winget(id).await?;
                    }
                }
            }
            let asset = github::latest(source).await?;
            log(format!("{} ({} bytes), sha256 {}", asset.name, asset.size, asset.sha256));
            let tools = Settings::load(env)?.tools_dir(env);
            let archive = tools.join("downloads").join(&asset.name);
            let total = asset.size;
            let report = progress.clone();
            hf::download_url(&asset.url, &archive, Some(&asset.sha256), None, &cancel, move |done| report(done, total))
                .await?;
            log("checksum verified, unpacking".into());
            let (from, into) = (archive.clone(), tools.join(&item.id));
            tokio::task::spawn_blocking(move || github::unzip(&from, &into)).await??;
            let _ = std::fs::remove_file(&archive);
            Ok(())
        }
        _ => bail!("this application cannot be installed automatically"),
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default)]
pub struct Summary {
    pub done: usize,
    pub skipped: usize,
    pub failed: usize,
}

pub async fn install(
    env: &Env,
    selection: &Selection,
    cancel: Arc<AtomicBool>,
    log: Log,
    progress: Arc<dyn Fn(u64, u64) + Send + Sync>,
) -> Result<Summary> {
    let mut summary = Summary::default();
    let total = (selection.apps.len() + selection.plugins.len() + selection.mcp.len() + selection.skills.len()) as u64;
    let mut step = 0;
    let apps = catalog::apps(env)?;
    let present = if selection.apps.is_empty() {
        BTreeSet::new()
    } else {
        store::installed(env).await.unwrap_or_default()
    };
    let check = |cancel: &AtomicBool| {
        if cancel.load(Ordering::SeqCst) {
            bail!("cancelled");
        }
        Ok(())
    };
    let mut record = |summary: &mut Summary, name: &str, result: Result<bool>| {
        match result {
            Ok(true) => {
                summary.done += 1;
                log(format!("{name}: installed"));
            }
            Ok(false) => {
                summary.skipped += 1;
                log(format!("{name}: already there"));
            }
            Err(e) => {
                summary.failed += 1;
                log(format!("{name}: {e:#}"));
            }
        }
        step += 1;
        progress(step, total);
    };

    for id in &selection.apps {
        check(&cancel)?;
        let item = apps.iter().find(|a| &a.id == id || a.winget.as_deref() == Some(id.as_str()));
        let result = match item {
            None => Err(anyhow::anyhow!("not in the catalog")),
            Some(item) => {
                let installed = item.winget.iter().chain(&item.aliases).any(|w| present.contains(w))
                    || (item.id == "ghidra" && github::find_ghidra(&Settings::load(env)?.tools_dir(env)).is_some());
                if installed {
                    Ok(false)
                } else {
                    install_app(env, item, cancel.clone(), log.clone(), Arc::new(|_, _| {})).await.map(|()| true)
                }
            }
        };
        record(&mut summary, item.map_or(id, |i| &i.name), result);
    }
    let have = toolplugins::installed(env)?;
    for id in &selection.plugins {
        check(&cancel)?;
        let result = if have.contains_key(id) {
            Ok(false)
        } else {
            toolplugins::install(env, id).await.map(|_| true)
        };
        record(&mut summary, id, result);
    }
    for (kind, picks) in [("mcp", &selection.mcp), ("skill", &selection.skills)] {
        for pick in picks {
            check(&cancel)?;
            let manifest = installer::manifest(env)?;
            let (existing, _) = ops::installed_for(&manifest, kind, &pick.id);
            let agents: Vec<AgentId> = pick.agents.iter().copied().filter(|a| !existing.contains(a)).collect();
            let result = if agents.is_empty() {
                Ok(false)
            } else {
                ops::pool_install(env, kind, &pick.id, &agents, pick.through_gateway, &BTreeMap::new())
                    .await
                    .and_then(|outcomes| match outcomes.into_iter().find_map(|o| o.error) {
                        Some(error) => Err(anyhow::anyhow!(error)),
                        None => Ok(true),
                    })
            };
            record(&mut summary, &pick.id, result);
        }
    }
    Ok(summary)
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Backup {
    pub alsore: u32,
    pub selection: Selection,
    pub custom_mcp: Vec<McpItem>,
    pub rules: Vec<memory::Rule>,
    pub language: Option<String>,
    pub theme: String,
}

fn secret_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "CONNECTION", "AUTH"].iter().any(|k| upper.contains(k))
}

fn without_secrets(mut item: McpItem) -> McpItem {
    for (key, value) in item.env.iter_mut() {
        let name = key.to_ascii_uppercase();
        *value = format!("{{{name}}}");
        if !item.ask.contains(&name) {
            item.ask.push(name);
        }
    }
    let mut hide_next = false;
    for arg in item.args.iter_mut() {
        if hide_next && !arg.starts_with('-') {
            *arg = "{SECRET}".into();
        }
        hide_next = false;
        if let Some((name, _)) = arg.split_once('=') {
            if secret_name(name) {
                *arg = format!("{name}={{SECRET}}");
            }
        } else if arg.starts_with('-') && secret_name(arg) {
            hide_next = true;
        } else if arg.contains("://") && arg.contains('@') {
            *arg = "{URL}".into();
        }
    }
    for needed in ["SECRET", "URL"] {
        if item.args.iter().any(|a| a.contains(&format!("{{{needed}}}"))) && !item.ask.iter().any(|a| a == needed) {
            item.ask.push(needed.into());
        }
    }
    item
}

pub async fn export(env: &Env) -> Result<Backup> {
    let present = store::installed(env).await.unwrap_or_default();
    let apps = catalog::apps(env)?
        .into_iter()
        .filter(|a| a.winget.iter().chain(&a.aliases).any(|w| present.contains(w)))
        .map(|a| a.id)
        .collect();
    let manifest = installer::manifest(env)?;
    let mut mcp: BTreeMap<String, Pick> = BTreeMap::new();
    let mut skills: BTreeMap<String, Pick> = BTreeMap::new();
    for (key, record) in &manifest {
        let mut parts = key.splitn(3, '|');
        let (Some(agent), Some(kind), Some(id)) = (parts.next().and_then(AgentId::parse), parts.next(), parts.next()) else {
            continue;
        };
        let list = match kind {
            "mcp" => &mut mcp,
            "skill" => &mut skills,
            _ => continue,
        };
        let pick = list.entry(id.to_string()).or_insert_with(|| Pick {
            id: id.to_string(),
            agents: Vec::new(),
            through_gateway: record.route.is_some(),
        });
        pick.agents.push(agent);
    }
    let settings = Settings::load(env)?;
    Ok(Backup {
        alsore: 1,
        selection: Selection {
            apps,
            plugins: toolplugins::installed(env)?.into_keys().collect(),
            mcp: mcp.into_values().collect(),
            skills: skills.into_values().collect(),
        },
        custom_mcp: catalog::mcp(env)?.into_iter().filter(|m| m.custom).map(without_secrets).collect(),
        rules: memory::load_rules(env)?,
        language: settings.language,
        theme: settings.theme,
    })
}

pub fn restore_data(env: &Env, backup: &Backup) -> Result<()> {
    if backup.alsore != 1 {
        bail!("this is not an alsoRE setup file");
    }
    for item in &backup.custom_mcp {
        if !catalog::mcp(env)?.iter().any(|m| m.id == item.id) {
            catalog::add_custom_mcp(env, item.clone())?;
        }
    }
    let mut rules = memory::load_rules(env)?;
    for rule in &backup.rules {
        if !rules.iter().any(|r| r.text == rule.text && r.kind == rule.kind) {
            rules.push(rule.clone());
        }
    }
    memory::save_rules(env, &rules)?;
    let mut settings = Settings::load(env)?;
    settings.language = backup.language.clone().or(settings.language);
    if !backup.theme.is_empty() {
        settings.theme = backup.theme.clone();
    }
    settings.save(env)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kit_entry_exists() {
        let env = crate::paths::temp_env("kits");
        let apps = catalog::apps(&env).unwrap();
        let plugins = toolplugins::catalog().unwrap();
        let mcp = catalog::mcp(&env).unwrap();
        let skills = catalog::skills(&env).unwrap();
        for kit in kits().unwrap() {
            for id in &kit.apps {
                assert!(apps.iter().any(|a| &a.id == id), "{}: app {id}", kit.id);
            }
            for id in &kit.plugins {
                assert!(plugins.iter().any(|p| &p.id == id && p.mode != "guide"), "{}: plugin {id}", kit.id);
            }
            for id in &kit.mcp {
                assert!(mcp.iter().any(|m| &m.id == id), "{}: server {id}", kit.id);
            }
            for id in &kit.skills {
                assert!(skills.iter().any(|s| &s.id == id), "{}: skill {id}", kit.id);
            }
        }
    }

    #[test]
    fn exported_servers_carry_no_credentials() {
        let item: McpItem = serde_json::from_str(
            r#"{"id":"x","name":"X","command":"run","args":["--api-key","sk-123","--token=abc","postgres://u:p@h/db","-v"],"env":{"my_secret":"zzz"}}"#,
        )
        .unwrap();
        let text = serde_json::to_string(&without_secrets(item)).unwrap();
        for leaked in ["sk-123", "abc", "u:p@h", "zzz"] {
            assert!(!text.contains(leaked), "{leaked} in {text}");
        }
        assert!(text.contains("\"-v\""));
    }
}
