mod agents;
mod jobs;
mod library;
mod workshop;

use re_core::Env;
use tauri::Manager;

pub struct State {
    pub env: Env,
    pub jobs: jobs::Jobs,
    pub writes: tokio::sync::Mutex<()>,
    pub chats: std::sync::Mutex<std::collections::HashMap<u64, std::sync::Arc<std::sync::atomic::AtomicBool>>>,
}

pub fn fail(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

pub fn run() {
    let env = Env::system().expect("cannot locate the user folders");
    env.migrate();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(State { env, jobs: Default::default(), writes: Default::default(), chats: Default::default() })
        .setup(|app| {
            let env = app.state::<State>().env.clone();
            let _ = re_core::ops::gateway_exe(&env);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            jobs::jobs_list,
            jobs::job_cancel,
            library::app_info,
            library::get_settings,
            library::save_settings,
            library::store_list,
            library::store_install,
            library::store_uninstall,
            library::store_launch,
            library::winget_search,
            library::app_details,
            library::winget_bootstrap,
            library::prerequisites,
            library::prerequisites_install,
            library::hf_search,
            library::hf_files,
            library::hf_token_set,
            library::hf_token_has,
            library::model_download,
            library::models_local,
            library::model_delete,
            library::ollama_import,
            agents::agents_list,
            agents::pool_list,
            agents::pool_install,
            agents::pool_remove,
            agents::pool_add_mcp,
            agents::pool_add_skill,
            agents::pool_delete,
            agents::catalog_update,
            agents::skill_preview,
            agents::registry_search,
            agents::memory_overview,
            agents::memory_edit,
            agents::tool_plugins,
            workshop::triage_analyze,
            workshop::workbench_info,
            workshop::workbench_open,
            workshop::sandbox_start,
            workshop::monitor_start,
            workshop::kernel_state,
            workshop::monitor_report,
            workshop::monitor_stop,
            workshop::monitor_folder,
            workshop::report_save,
            workshop::kits_list,
            workshop::bundle_install,
            workshop::backup_export,
            workshop::backup_load,
            workshop::backup_restore_data,
            workshop::mcp_test,
            workshop::updates_check,
            workshop::updates_apply,
            workshop::chat_send,
            workshop::vt_key_set,
            workshop::vt_key_has,
            workshop::vt_lookup,
            workshop::vt_upload,
            workshop::prompts_get,
            workshop::prompts_save,
            workshop::chat_stop,
            agents::tool_plugin_install,
            agents::tool_plugin_remove,
            agents::plugins_status,
            agents::plugin_install,
            agents::plugin_remove,
            agents::vsix_install,
            agents::gateway_stats,
            agents::memory_list,
            agents::memory_read,
            agents::memory_write,
            agents::memory_delete,
            agents::rules_get,
            agents::rules_save,
            agents::rules_preview,
            agents::rules_apply,
            agents::backups_list,
            agents::backup_restore,
            agents::quota_get,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the application");
}
