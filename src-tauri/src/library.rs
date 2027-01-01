use crate::{fail, jobs, State};
use anyhow::{bail, Context};
use re_core::bundle;
use re_core::catalog::{self, AppItem};
use re_core::settings::Settings;
use re_core::{fsx, github, hf, proc, store, Env};
use std::sync::Arc;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    data_dir: PathBuf,
    updates_configured: bool,
}

#[tauri::command]
pub async fn app_info(app: AppHandle, state: tauri::State<'_, State>) -> Result<AppInfo, String> {
    let updater = app.config().plugins.0.get("updater").cloned().unwrap_or_default();
    let has_key = updater["pubkey"].as_str().is_some_and(|k| !k.is_empty());
    let has_repo = !updater["endpoints"].to_string().contains("OWNER/REPO");
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        data_dir: state.env.data.clone(),
        updates_configured: has_key && has_repo,
    })
}

#[tauri::command]
pub async fn get_settings(state: tauri::State<'_, State>) -> Result<Settings, String> {
    Settings::load(&state.env).map_err(fail)
}

#[tauri::command]
pub async fn save_settings(state: tauri::State<'_, State>, settings: Settings) -> Result<(), String> {
    settings.save(&state.env).map_err(fail)
}

fn ida_installs() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .filter_map(|root| std::fs::read_dir(root).ok())
        .flat_map(|dir| dir.flatten())
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            (name.starts_with("ida professional") || name.starts_with("ida pro")) && e.path().join("ida.exe").exists()
        })
        .map(|e| e.path())
        .collect()
}

#[derive(Serialize)]
pub struct StoreApp {
    #[serde(flatten)]
    item: AppItem,
    installed: bool,
    path: Option<PathBuf>,
}

#[derive(Serialize)]
pub struct Store {
    installed_ids: BTreeSet<String>,
    winget: Option<String>,
    apps: Vec<StoreApp>,
    error: Option<String>,
}

#[tauri::command]
pub async fn store_list(state: tauri::State<'_, State>) -> Result<Store, String> {
    let env = &state.env;
    let settings = Settings::load(env).map_err(fail)?;
    let winget = store::winget_version().await;
    let mut error = None;
    let mut installed_ids = BTreeSet::new();
    if winget.is_some() {
        match store::installed(env).await {
            Ok(ids) => installed_ids = ids,
            Err(e) => error = Some(fail(e)),
        }
    }
    let apps = catalog::apps(env)
        .map_err(fail)?
        .into_iter()
        .map(|item| {
            let path = match item.id.as_str() {
                "ghidra" => github::find_ghidra(&settings.tools_dir(env)),
                "ida-pro" => ida_installs().pop(),
                _ => None,
            };
            let installed = path.is_some() || item.winget.iter().chain(&item.aliases).any(|id| installed_ids.contains(id));
            StoreApp { item, installed, path }
        })
        .collect();
    Ok(Store { installed_ids, winget, apps, error })
}

fn app_item(env: &Env, id: &str) -> anyhow::Result<AppItem> {
    catalog::apps(env)?.into_iter().find(|a| a.id == id).context("unknown app")
}

async fn winget_job(job: &jobs::Handle, args: Vec<String>) -> anyhow::Result<()> {
    job.log(format!("winget {}", args.join(" ")));
    let log = job.clone();
    let code = proc::run_streaming("winget", &args, job.cancel.clone(), move |line| log.log(line)).await?;
    if code != 0 {
        bail!("winget exited with code {code:#010x}");
    }
    Ok(())
}

async fn resolve_app(env: &Env, id: &str) -> anyhow::Result<AppItem> {
    let Some(package) = id.strip_prefix("winget:") else { return app_item(env, id) };
    let index = store::index_path().await.context("the winget index was not found")?;
    let found = store::find_in_index(&index, package)?.context("unknown package")?;
    Ok(AppItem {
        id: id.to_string(),
        name: found.name,
        category: "winget".into(),
        winget: Some(found.id),
        aliases: Vec::new(),
        github: None,
        homepage: None,
        icon: None,
        description: Default::default(),
        tag: None,
        depends: Vec::new(),
    })
}

#[tauri::command]
pub async fn winget_search(query: String) -> Result<Vec<store::Package>, String> {
    let index = store::index_path().await.ok_or("the winget index was not found")?;
    store::search_index(&index, &query, 60).map_err(fail)
}

#[tauri::command]
pub async fn app_details(state: tauri::State<'_, State>, id: String) -> Result<store::Details, String> {
    let item = resolve_app(&state.env, &id).await.map_err(fail)?;
    let Some(winget) = item.winget else { return Ok(Default::default()) };
    let index = store::index_path().await.ok_or("the winget index was not found")?;
    match store::find_in_index(&index, &winget).map_err(fail)? {
        Some(package) => Ok(store::details(&package).await),
        None => Ok(Default::default()),
    }
}

#[tauri::command]
pub async fn store_install(app: AppHandle, state: tauri::State<'_, State>, id: String) -> Result<u64, String> {
    let env = state.env.clone();
    let item = resolve_app(&env, &id).await.map_err(fail)?;
    jobs::spawn(&app, format!("app:{id}"), item.name.clone(), move |job| async move {
        let log = job.clone();
        let progress = job.clone();
        bundle::install_app(
            &env,
            &item,
            job.cancel.clone(),
            Arc::new(move |line| log.log(line)),
            Arc::new(move |done, total| progress.progress(done, total)),
        )
        .await
    })
}

#[tauri::command]
pub async fn store_uninstall(app: AppHandle, state: tauri::State<'_, State>, id: String) -> Result<u64, String> {
    let env = state.env.clone();
    let item = resolve_app(&env, &id).await.map_err(fail)?;
    jobs::spawn(&app, format!("app:{id}"), item.name.clone(), move |job| async move {
        match (&item.winget, &item.github) {
            (Some(winget), _) => winget_job(&job, store::uninstall_args(winget)).await,
            (None, Some(_)) => {
                let dir = Settings::load(&env)?.tools_dir(&env).join(&item.id);
                tokio::task::spawn_blocking(move || std::fs::remove_dir_all(dir)).await??;
                Ok(())
            }
            _ => bail!("this application cannot be removed from here"),
        }
    })
}

#[tauri::command]
pub async fn store_launch(state: tauri::State<'_, State>, id: String) -> Result<(), String> {
    if id != "ghidra" {
        return Err("only Ghidra can be started from here".into());
    }
    let tools = Settings::load(&state.env).map_err(fail)?.tools_dir(&state.env);
    let dir = github::find_ghidra(&tools).ok_or("Ghidra is not installed")?;
    proc::command("cmd")
        .arg("/c")
        .arg(dir.join("ghidraRun.bat"))
        .current_dir(&dir)
        .spawn()
        .map_err(fail)?;
    Ok(())
}

async fn bootstrap_winget(job: &jobs::Handle) -> anyhow::Result<()> {
    let args: Vec<String> = ["-NoProfile", "-NonInteractive", "-Command", store::BOOTSTRAP_SCRIPT]
        .map(String::from)
        .to_vec();
    let log = job.clone();
    let code = proc::run_streaming("powershell", &args, job.cancel.clone(), move |l| log.log(l)).await?;
    if code != 0 || store::winget_version().await.is_none() {
        bail!("winget could not be installed");
    }
    Ok(())
}

#[tauri::command]
pub async fn winget_bootstrap(app: AppHandle) -> Result<u64, String> {
    jobs::spawn(&app, "winget".into(), "winget".into(), |job| async move { bootstrap_winget(&job).await })
}

#[tauri::command]
pub async fn prerequisites() -> Vec<&'static str> {
    store::missing_prerequisites().await
}

#[tauri::command]
pub async fn prerequisites_install(app: AppHandle, ids: Vec<String>) -> Result<u64, String> {
    let chosen: Vec<_> = store::PREREQUISITES.into_iter().filter(|(id, ..)| ids.iter().any(|i| i == id)).collect();
    if chosen.is_empty() {
        return Err("nothing to install".into());
    }
    let title = chosen.iter().map(|(id, ..)| *id).collect::<Vec<_>>().join(", ");
    jobs::spawn(&app, "prerequisites".into(), title, move |job| async move {
        if store::winget_version().await.is_none() {
            bootstrap_winget(&job).await?;
        }
        for package in chosen.iter().filter_map(|(_, _, package)| *package) {
            winget_job(&job, store::install_args(package)).await?;
        }
        Ok(())
    })
}

fn token_entry() -> anyhow::Result<keyring::Entry> {
    Ok(keyring::Entry::new(re_core::paths::APP_ID, "huggingface")?)
}

fn hf_token() -> Option<String> {
    token_entry().ok()?.get_password().ok()
}

#[tauri::command]
pub async fn hf_token_set(token: String) -> Result<(), String> {
    let entry = token_entry().map_err(fail)?;
    if token.trim().is_empty() {
        return match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(fail(e)),
        };
    }
    entry.set_password(token.trim()).map_err(fail)
}

#[tauri::command]
pub async fn hf_token_has() -> Result<bool, String> {
    Ok(hf_token().is_some())
}

#[tauri::command]
pub async fn hf_search(query: String, kind: String, sort: String, limit: usize) -> Result<Vec<hf::Model>, String> {
    hf::search(&query, &kind, &sort, limit, hf_token().as_deref()).await.map_err(fail)
}

fn total_memory() -> u64 {
    match sysinfo::System::new() {
        Ok(mut system) => {
            system.refresh_memory();
            system.total_memory()
        }
        Err(_) => 0,
    }
}

async fn gpu_memory() -> Option<u64> {
    let out = proc::run("nvidia-smi", &["--query-gpu=memory.total", "--format=csv,noheader,nounits"]).await.ok()?;
    let mib = out.stdout.lines().filter_map(|l| l.trim().parse::<u64>().ok()).max()?;
    Some(mib * 1024 * 1024)
}

#[tauri::command]
pub async fn hf_files(repo: String) -> Result<Value, String> {
    let variants = hf::files(&repo, hf_token().as_deref()).await.map_err(fail)?;
    let ram = total_memory();
    Ok(json!({ "variants": variants, "ram": ram, "vram": gpu_memory().await }))
}

fn models_dir(env: &Env) -> anyhow::Result<PathBuf> {
    Ok(Settings::load(env)?.models_dir(env))
}

#[tauri::command]
pub async fn model_download(
    app: AppHandle,
    state: tauri::State<'_, State>,
    repo: String,
    variant: String,
) -> Result<u64, String> {
    let dir = models_dir(&state.env).map_err(fail)?;
    let title = format!("{repo}: {variant}");
    jobs::spawn(&app, format!("model:{repo}:{variant}"), title, move |job| async move {
        let token = hf_token();
        let chosen = hf::files(&repo, token.as_deref())
            .await?
            .into_iter()
            .find(|v| v.name == variant)
            .context("that file is no longer in the repository")?;
        let target = dir.join(repo.replace('/', "__"));
        let total = chosen.size;
        let mut before = 0;
        for part in chosen.parts {
            job.log(&part.path);
            let progress = job.clone();
            hf::download_url(
                &hf::resolve_url(&repo, &part.path),
                &target.join(&part.path),
                part.sha256.as_deref(),
                token.as_deref(),
                &job.cancel,
                move |done| progress.progress(before + done, total),
            )
            .await?;
            before += part.size;
        }
        job.log(if total > 0 { "saved and verified" } else { "saved" });
        Ok(())
    })
}

#[derive(Serialize)]
pub struct LocalModel {
    repo: String,
    name: String,
    path: PathBuf,
    size: u64,
}

fn scan(dir: &Path, repo: &str, depth: u8, out: &mut Vec<LocalModel>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() && depth > 0 {
            let repo = if repo.is_empty() { name.replace("__", "/") } else { repo.to_string() };
            scan(&path, &repo, depth - 1, out);
        } else if name.to_ascii_lowercase().ends_with(".gguf") {
            let size = entry.metadata().map_or(0, |m| m.len());
            out.push(LocalModel { repo: repo.to_string(), name, path, size });
        }
    }
}

#[tauri::command]
pub async fn models_local(state: tauri::State<'_, State>) -> Result<Value, String> {
    let mut files = Vec::new();
    scan(&models_dir(&state.env).map_err(fail)?, "", 3, &mut files);
    let installed = proc::which("ollama").is_some();
    let ollama = store::ollama_tags().await;
    let models: Vec<Value> = ollama
        .as_ref()
        .and_then(|v| v["models"].as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .map(|m| json!({ "name": m["name"], "size": m["size"] }))
        .collect();
    Ok(json!({ "files": files, "ollama": { "installed": installed, "running": ollama.is_some(), "models": models } }))
}

fn inside_models(env: &Env, path: &Path) -> anyhow::Result<PathBuf> {
    let root = std::fs::canonicalize(models_dir(env)?)?;
    let full = std::fs::canonicalize(path)?;
    if !full.starts_with(&root) || !full.is_file() {
        bail!("not a downloaded model");
    }
    Ok(full)
}

#[tauri::command]
pub async fn model_delete(state: tauri::State<'_, State>, path: PathBuf) -> Result<(), String> {
    let full = inside_models(&state.env, &path).map_err(fail)?;
    std::fs::remove_file(full).map_err(fail)
}

#[tauri::command]
pub async fn ollama_import(
    app: AppHandle,
    state: tauri::State<'_, State>,
    path: PathBuf,
    name: String,
) -> Result<u64, String> {
    let valid = !name.is_empty()
        && !name.starts_with('-')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c));
    if !valid {
        return Err("use letters, digits, dash, dot or colon in the name".into());
    }
    inside_models(&state.env, &path).map_err(fail)?;
    let env = state.env.clone();
    jobs::spawn(&app, format!("ollama:{name}"), format!("ollama create {name}"), move |job| async move {
        let modelfile = env.data.join("modelfiles").join(format!("{}.Modelfile", name.replace(':', "_")));
        fsx::write_atomic(&modelfile, format!("FROM \"{}\"\n", path.display()).as_bytes())?;
        let args = vec!["create".into(), name, "-f".into(), modelfile.to_string_lossy().into_owned()];
        let log = job.clone();
        let code = proc::run_streaming("ollama", &args, job.cancel.clone(), move |l| log.log(l)).await?;
        if code != 0 {
            bail!("ollama exited with code {code}");
        }
        Ok(())
    })
}

pub fn resource(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    app.path()
        .resolve(name, tauri::path::BaseDirectory::Resource)
        .map_err(fail)
}
