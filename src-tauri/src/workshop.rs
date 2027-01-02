use crate::{fail, jobs, State};
use re_core::bundle::{self, Backup, Kit, Selection, Summary};
use re_core::ollama::{self, Message};
use re_core::triage::{self, Report};
use re_core::{maintenance, proc, toolplugins, virustotal, workbench};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(work).await.map_err(fail)?.map_err(fail)
}

#[tauri::command]
pub async fn triage_analyze(path: PathBuf) -> Result<Report, String> {
    let target = path.clone();
    let mut report = blocking(move || triage::analyze(&target)).await?;
    if proc::which("diec").is_some() {
        let file = path.to_string_lossy().into_owned();
        if let Ok(out) = proc::run("diec", &["-j", &file]).await {
            let start = out.stdout.find('{').unwrap_or(0);
            if let Ok(value) = serde_json::from_str::<Value>(&out.stdout[start..]) {
                report.packer = triage::Packer { names: triage::die_packers(&value), source: "die" };
            }
        }
    }
    Ok(report)
}

#[tauri::command]
pub async fn workbench_info(state: tauri::State<'_, State>) -> Result<Value, String> {
    let env = &state.env;
    Ok(json!({
        "tools": workbench::tools(env).map_err(fail)?,
        "sandbox": workbench::sandbox_info(env).map_err(fail)?,
    }))
}

#[tauri::command]
pub async fn workbench_open(state: tauri::State<'_, State>, tool: String, path: PathBuf) -> Result<(), String> {
    workbench::open(&state.env, &tool, &path).map_err(fail)
}

#[tauri::command]
pub async fn sandbox_start(state: tauri::State<'_, State>, path: PathBuf, tools: Vec<String>) -> Result<(), String> {
    let env = state.env.clone();
    blocking(move || workbench::start_sandbox(&env, &path, &tools)).await
}

fn monitor_exe() -> anyhow::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe.parent().map(|d| d.join("alsore-agent.exe")).unwrap_or_default())
}

#[tauri::command]
pub async fn monitor_start(state: tauri::State<'_, State>, path: PathBuf, options: workbench::MonitorOptions) -> Result<String, String> {
    let env = state.env.clone();
    blocking(move || workbench::start_monitor(&env, &path, &monitor_exe()?, &options)).await
}

#[derive(serde::Serialize)]
pub struct KernelState {
    ready: bool,
    folder: PathBuf,
}

#[tauri::command]
pub async fn kernel_state(state: tauri::State<'_, State>) -> Result<KernelState, String> {
    Ok(KernelState { ready: workbench::kernel_ready(&state.env), folder: workbench::kernel_folder(&state.env) })
}

#[tauri::command]
pub async fn monitor_report(state: tauri::State<'_, State>, id: String) -> Result<re_core::behaviour::Report, String> {
    let env = state.env.clone();
    blocking(move || workbench::monitor_report(&env, &id)).await
}

#[tauri::command]
pub async fn monitor_stop(state: tauri::State<'_, State>, id: String) -> Result<(), String> {
    workbench::monitor_stop(&state.env, &id).map_err(fail)
}

#[tauri::command]
pub async fn monitor_folder(state: tauri::State<'_, State>, id: String) -> Result<(), String> {
    let folder = workbench::monitor_folder(&state.env, &id).map_err(fail)?;
    proc::command("explorer.exe").arg(folder).spawn().map_err(fail)?;
    Ok(())
}

fn text_target(path: &Path) -> Result<(), String> {
    let allowed = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("json"));
    if allowed {
        Ok(())
    } else {
        Err("choose a .md or .json file".into())
    }
}

#[tauri::command]
pub async fn report_save(path: PathBuf, content: String) -> Result<(), String> {
    text_target(&path)?;
    std::fs::write(path, content).map_err(fail)
}

#[tauri::command]
pub async fn kits_list() -> Result<Vec<Kit>, String> {
    bundle::kits().map_err(fail)
}

fn summary_line(s: Summary) -> String {
    format!("installed {}, already there {}, failed {}", s.done, s.skipped, s.failed)
}

#[tauri::command]
pub async fn bundle_install(
    app: AppHandle,
    state: tauri::State<'_, State>,
    title: String,
    selection: Selection,
) -> Result<u64, String> {
    let env = state.env.clone();
    jobs::spawn(&app, "bundle".into(), title, move |job| async move {
        let log = job.clone();
        let progress = job.clone();
        let summary = bundle::install(
            &env,
            &selection,
            job.cancel.clone(),
            Arc::new(move |line| log.log(line)),
            Arc::new(move |done, total| progress.progress(done, total)),
        )
        .await?;
        job.log(summary_line(summary));
        if summary.failed > 0 {
            anyhow::bail!(summary_line(summary));
        }
        Ok(())
    })
}

#[tauri::command]
pub async fn backup_export(state: tauri::State<'_, State>, path: PathBuf) -> Result<(), String> {
    text_target(&path)?;
    let backup = bundle::export(&state.env).await.map_err(fail)?;
    std::fs::write(path, serde_json::to_string_pretty(&backup).map_err(fail)?).map_err(fail)
}

fn read_backup(path: &Path) -> Result<Backup, String> {
    let size = std::fs::metadata(path).map_err(fail)?.len();
    if size > 5_000_000 {
        return Err("this is not an alsoRE setup file".into());
    }
    let text = std::fs::read_to_string(path).map_err(fail)?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "this is not an alsoRE setup file".to_string())
}

#[tauri::command]
pub async fn backup_load(path: PathBuf) -> Result<Backup, String> {
    read_backup(&path)
}

#[tauri::command]
pub async fn backup_restore_data(state: tauri::State<'_, State>, path: PathBuf) -> Result<(), String> {
    let _guard = state.writes.lock().await;
    bundle::restore_data(&state.env, &read_backup(&path)?).map_err(fail)
}

#[tauri::command]
pub async fn mcp_test(
    state: tauri::State<'_, State>,
    id: String,
    values: Option<BTreeMap<String, String>>,
) -> Result<maintenance::Health, String> {
    let env = state.env.clone();
    blocking(move || maintenance::test_server(&env, &id, &values.unwrap_or_default())).await
}

#[tauri::command]
pub async fn updates_check(state: tauri::State<'_, State>) -> Result<Value, String> {
    let env = &state.env;
    let mut items = Vec::new();
    let mut errors = Vec::new();
    for (name, result) in [
        ("winget", maintenance::app_updates(env).await),
        ("plugins", maintenance::plugin_updates(env).await),
        ("mcp", maintenance::mcp_updates(env).await),
    ] {
        match result {
            Ok(found) => items.extend(found),
            Err(e) => errors.push(format!("{name}: {e:#}")),
        }
    }
    Ok(json!({ "items": items, "errors": errors }))
}

#[tauri::command]
pub async fn updates_apply(
    app: AppHandle,
    state: tauri::State<'_, State>,
    items: Vec<maintenance::Update>,
) -> Result<u64, String> {
    let env = state.env.clone();
    jobs::spawn(&app, "updates".into(), format!("{} updates", items.len()), move |job| async move {
        let total = items.len() as u64;
        let mut failed = 0;
        for (n, item) in items.iter().enumerate() {
            if job.cancel.load(Ordering::SeqCst) {
                anyhow::bail!("cancelled");
            }
            job.log(format!("{} {} -> {}", item.name, item.current, item.latest));
            let result = match item.kind.as_str() {
                "app" => {
                    let args = ["upgrade", "--id", &item.id, "--exact", "--source", "winget", "--accept-source-agreements", "--accept-package-agreements", "--disable-interactivity"]
                        .map(String::from)
                        .to_vec();
                    let log = job.clone();
                    match proc::run_streaming("winget", &args, job.cancel.clone(), move |l| log.log(l)).await {
                        Ok(0) => Ok(()),
                        Ok(code) => Err(anyhow::anyhow!("winget exited with code {code:#010x}")),
                        Err(e) => Err(e),
                    }
                }
                "plugin" => toolplugins::install(&env, &item.id).await.map(|_| ()),
                "mcp" => maintenance::update_server(&env, &item.id, &item.latest).await,
                other => Err(anyhow::anyhow!("unknown kind {other}")),
            };
            if let Err(e) = result {
                failed += 1;
                job.log(format!("{}: {e:#}", item.name));
            }
            job.progress(n as u64 + 1, total);
        }
        if failed > 0 {
            anyhow::bail!("{failed} of {total} updates failed");
        }
        Ok(())
    })
}

#[tauri::command]
pub async fn chat_send(
    app: AppHandle,
    state: tauri::State<'_, State>,
    id: u64,
    model: String,
    messages: Vec<Message>,
) -> Result<(), String> {
    let cancel = Arc::new(AtomicBool::new(false));
    state.chats.lock().map_err(fail)?.insert(id, cancel.clone());
    let result = ollama::chat(&model, &messages, &cancel, |text| {
        let _ = app.emit("chat", json!({ "id": id, "text": text }));
    })
    .await;
    state.chats.lock().map_err(fail)?.remove(&id);
    result.map_err(fail)
}

#[tauri::command]
pub async fn chat_stop(state: tauri::State<'_, State>, id: u64) -> Result<(), String> {
    if let Some(flag) = state.chats.lock().map_err(fail)?.get(&id) {
        flag.store(true, Ordering::SeqCst);
    }
    Ok(())
}

#[tauri::command]
pub async fn vt_key_set(key: String) -> Result<(), String> {
    virustotal::set_key(&key).map_err(fail)
}

#[tauri::command]
pub async fn vt_key_has() -> Result<bool, String> {
    Ok(virustotal::has_key())
}

#[tauri::command]
pub async fn vt_lookup(kind: String, value: String) -> Result<virustotal::Report, String> {
    virustotal::lookup(&kind, &value).await.map_err(fail)
}

#[tauri::command]
pub async fn vt_upload(path: PathBuf) -> Result<(), String> {
    virustotal::upload(&path).await.map_err(fail)
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Prompt {
    id: String,
    title: String,
    text: String,
}

#[tauri::command]
pub async fn prompts_get(state: tauri::State<'_, State>) -> Result<Vec<Prompt>, String> {
    re_core::fsx::read_json(&state.env.data.join("prompts.json")).map_err(fail)
}

#[tauri::command]
pub async fn prompts_save(state: tauri::State<'_, State>, prompts: Vec<Prompt>) -> Result<(), String> {
    let _guard = state.writes.lock().await;
    re_core::fsx::write_json(&state.env.data.join("prompts.json"), &prompts).map_err(fail)
}
