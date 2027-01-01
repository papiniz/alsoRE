use crate::{fail, jobs, library, State};
use anyhow::bail;
use re_core::agents::{self, AgentId, AgentInfo};
use re_core::catalog::{self, McpItem};
use re_core::settings::Settings;
use re_core::{fsx, gateway, installer, memory, ops, proc, quota, registry, sources, toolplugins, Env};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

const BRAND: &str = include_str!("../../brand.json");

fn repo() -> String {
    serde_json::from_str::<Value>(BRAND)
        .ok()
        .and_then(|v| v["repo"].as_str().map(String::from))
        .unwrap_or_default()
}

#[tauri::command]
pub async fn agents_list(state: tauri::State<'_, State>) -> Result<Vec<AgentInfo>, String> {
    Ok(agents::list(&state.env))
}

#[tauri::command]
pub async fn pool_list(state: tauri::State<'_, State>) -> Result<Value, String> {
    ops::pool_list(&state.env).map_err(fail)
}

#[tauri::command]
pub async fn pool_install(
    state: tauri::State<'_, State>,
    kind: String,
    id: String,
    agents: Vec<AgentId>,
    through_gateway: bool,
    values: Option<BTreeMap<String, String>>,
) -> Result<Vec<ops::Outcome>, String> {
    let _guard = state.writes.lock().await;
    ops::pool_install(&state.env, &kind, &id, &agents, through_gateway, &values.unwrap_or_default())
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn pool_remove(
    state: tauri::State<'_, State>,
    kind: String,
    id: String,
    agents: Vec<AgentId>,
) -> Result<Vec<ops::Outcome>, String> {
    let _guard = state.writes.lock().await;
    Ok(ops::pool_remove(&state.env, &kind, &id, &agents))
}

#[tauri::command]
pub async fn skill_preview(state: tauri::State<'_, State>, id: String) -> Result<String, String> {
    let skill = ops::find_skill(&state.env, &id).map_err(fail)?;
    sources::preview(&skill).await.map_err(fail)
}

#[tauri::command]
pub async fn registry_search(query: String) -> Result<Vec<McpItem>, String> {
    registry::search(&query).await.map_err(fail)
}

#[tauri::command]
pub async fn pool_add_mcp(state: tauri::State<'_, State>, item: McpItem) -> Result<(), String> {
    catalog::add_custom_mcp(&state.env, item).map_err(fail)
}

#[tauri::command]
pub async fn pool_add_skill(state: tauri::State<'_, State>, folder: PathBuf) -> Result<String, String> {
    catalog::add_custom_skill(&state.env, &folder).map_err(fail)
}

#[tauri::command]
pub async fn pool_delete(state: tauri::State<'_, State>, kind: String, id: String) -> Result<(), String> {
    let _guard = state.writes.lock().await;
    let env = &state.env;
    for agent in AgentId::ALL {
        if kind == "mcp" {
            installer::remove_mcp(env, &id, agent).map_err(fail)?;
        } else {
            installer::remove_skill(env, &id, agent).map_err(fail)?;
        }
    }
    if kind == "mcp" {
        catalog::delete_custom_mcp(env, &id).map_err(fail)
    } else {
        catalog::delete_custom_skill(env, &id).map_err(fail)
    }
}

#[tauri::command]
pub async fn catalog_update(state: tauri::State<'_, State>) -> Result<(), String> {
    catalog::update_from(&state.env, &repo()).await.map_err(fail)
}

const IDES: [(&str, &str, &str); 2] = [
    ("antigravity-ide", "Antigravity IDE", "antigravity-ide"),
    ("vscode", "VS Code", "code"),
];

fn ide_cli(env: &Env, id: &str, program: &str) -> Option<PathBuf> {
    proc::which(program).or_else(|| {
        let folder = if id == "vscode" { "Microsoft VS Code" } else { "Antigravity IDE" };
        let path = env.local_app_data.join("Programs").join(folder).join("bin").join(format!("{program}.cmd"));
        path.exists().then_some(path)
    })
}

#[tauri::command]
pub async fn plugins_status(state: tauri::State<'_, State>) -> Result<Value, String> {
    let env = &state.env;
    let ides: Vec<Value> = IDES
        .iter()
        .map(|(id, name, program)| json!({ "id": id, "name": name, "found": ide_cli(env, id, program).is_some() }))
        .collect();
    let commands: Vec<String> = catalog::skills(env)
        .map_err(fail)?
        .into_iter()
        .filter(|s| s.kind == "command")
        .map(|s| s.id)
        .collect();
    Ok(json!({ "agents": ops::plugin_status(env).map_err(fail)?, "ides": ides, "commands": commands }))
}

#[tauri::command]
pub async fn plugin_install(state: tauri::State<'_, State>, agent: AgentId) -> Result<ops::Outcome, String> {
    let _guard = state.writes.lock().await;
    Ok(ops::plugin_install(&state.env, agent))
}

#[tauri::command]
pub async fn plugin_remove(state: tauri::State<'_, State>, agent: AgentId) -> Result<ops::Outcome, String> {
    let _guard = state.writes.lock().await;
    Ok(ops::plugin_remove(&state.env, agent))
}

#[tauri::command]
pub async fn vsix_install(app: AppHandle, state: tauri::State<'_, State>, ide: String) -> Result<u64, String> {
    let (id, name, program) = IDES.into_iter().find(|i| i.0 == ide).ok_or("unknown IDE")?;
    let cli = ide_cli(&state.env, id, program).ok_or("the IDE command line tool was not found")?;
    let vsix = library::resource(&app, "alsore.vsix")?;
    ops::gateway_exe(&state.env).map_err(fail)?;
    jobs::spawn(&app, format!("vsix:{id}"), format!("{name}: alsore.vsix"), move |job| async move {
        let program = cli.to_string_lossy().into_owned();
        let old = ["--uninstall-extension", "re-workbench.re-workbench"].map(String::from).to_vec();
        let _ = proc::run_streaming(&program, &old, job.cancel.clone(), |_| {}).await;
        let args = vec!["--install-extension".into(), vsix.to_string_lossy().into_owned(), "--force".into()];
        let log = job.clone();
        let code = proc::run_streaming(&program, &args, job.cancel.clone(), move |l| log.log(l)).await?;
        if code != 0 {
            bail!("the IDE exited with code {code}");
        }
        Ok(())
    })
}

#[tauri::command]
pub async fn gateway_stats(state: tauri::State<'_, State>) -> Result<gateway::Stats, String> {
    Ok(gateway::total_stats(&state.env))
}

fn projects(env: &Env) -> Result<Vec<PathBuf>, String> {
    Ok(Settings::load(env).map_err(fail)?.project_dirs)
}

#[tauri::command]
pub async fn memory_list(state: tauri::State<'_, State>) -> Result<Vec<memory::MemoryFile>, String> {
    Ok(memory::list(&state.env, &projects(&state.env)?))
}

#[tauri::command]
pub async fn memory_read(state: tauri::State<'_, State>, path: PathBuf) -> Result<String, String> {
    memory::read(&state.env, &projects(&state.env)?, &path).map_err(fail)
}

#[tauri::command]
pub async fn memory_write(state: tauri::State<'_, State>, path: PathBuf, content: String) -> Result<(), String> {
    let _guard = state.writes.lock().await;
    memory::write(&state.env, &projects(&state.env)?, &path, &content).map_err(fail)
}

#[tauri::command]
pub async fn memory_delete(state: tauri::State<'_, State>, paths: Vec<PathBuf>) -> Result<(), String> {
    let _guard = state.writes.lock().await;
    let projects = projects(&state.env)?;
    for path in paths {
        memory::delete(&state.env, &projects, Path::new(&path)).map_err(fail)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn rules_get(state: tauri::State<'_, State>) -> Result<Vec<memory::Rule>, String> {
    memory::load_rules(&state.env).map_err(fail)
}

#[tauri::command]
pub async fn rules_save(state: tauri::State<'_, State>, rules: Vec<memory::Rule>) -> Result<(), String> {
    memory::save_rules(&state.env, &rules).map_err(fail)
}

#[tauri::command]
pub async fn rules_preview(
    state: tauri::State<'_, State>,
    rules: Vec<memory::Rule>,
) -> Result<Vec<memory::Change>, String> {
    memory::preview(&state.env, &rules).map_err(fail)
}

#[tauri::command]
pub async fn rules_apply(state: tauri::State<'_, State>, rules: Vec<memory::Rule>) -> Result<usize, String> {
    let _guard = state.writes.lock().await;
    memory::save_rules(&state.env, &rules).map_err(fail)?;
    memory::apply(&state.env, &rules).map_err(fail)
}

#[tauri::command]
pub async fn backups_list(state: tauri::State<'_, State>) -> Result<Vec<fsx::Backup>, String> {
    let mut list = fsx::list_backups(&state.env).map_err(fail)?;
    list.truncate(100);
    Ok(list)
}

#[tauri::command]
pub async fn backup_restore(state: tauri::State<'_, State>, id: String) -> Result<(), String> {
    let _guard = state.writes.lock().await;
    fsx::restore(&state.env, &id).map_err(fail)
}

#[tauri::command]
pub async fn memory_overview(state: tauri::State<'_, State>) -> Result<memory::Overview, String> {
    let env = state.env.clone();
    let projects = projects(&env)?;
    tokio::task::spawn_blocking(move || memory::overview(&env, &projects)).await.map_err(fail)
}

#[tauri::command]
pub async fn memory_edit(state: tauri::State<'_, State>, edits: Vec<memory::Edit>) -> Result<usize, String> {
    let _guard = state.writes.lock().await;
    memory::edit(&state.env, &projects(&state.env)?, &edits).map_err(fail)
}

#[tauri::command]
pub async fn quota_get(state: tauri::State<'_, State>) -> Result<Vec<quota::AgentQuota>, String> {
    ops::quota_all(&state.env).await.map_err(fail)
}

#[tauri::command]
pub async fn tool_plugins(state: tauri::State<'_, State>) -> Result<Value, String> {
    let env = &state.env;
    Ok(json!({
        "plugins": toolplugins::catalog().map_err(fail)?,
        "installed": toolplugins::installed(env).map_err(fail)?,
        "hosts": toolplugins::hosts(env).map_err(fail)?,
    }))
}

#[tauri::command]
pub async fn tool_plugin_install(app: AppHandle, state: tauri::State<'_, State>, id: String) -> Result<u64, String> {
    let env = state.env.clone();
    let plugin = toolplugins::catalog()
        .map_err(fail)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or("unknown plugin")?;
    jobs::spawn(&app, format!("plugin:{id}"), plugin.name, move |job| async move {
        job.log(plugin.url.clone().unwrap_or_else(|| format!("github.com/{}", plugin.repo)));
        let record = toolplugins::install(&env, &plugin.id).await?;
        for file in &record.files {
            job.log(file.display().to_string());
        }
        if !record.verified {
            job.log("the release publishes no checksum; the download could not be verified");
        }
        Ok(())
    })
}

#[tauri::command]
pub async fn tool_plugin_remove(state: tauri::State<'_, State>, id: String) -> Result<(), String> {
    let _guard = state.writes.lock().await;
    toolplugins::remove(&state.env, &id).map_err(fail)
}
