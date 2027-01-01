#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const PAYLOAD: &[u8] = include_bytes!(env!("ALSORE_PAYLOAD"));
const EXE: &str = "alsoRE.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

fn quiet(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).creation_flags(CREATE_NO_WINDOW).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn previous_dir() -> Option<PathBuf> {
    let text = quiet(
        "reg",
        &["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\alsoRE", "/v", "UninstallString"],
    )?;
    parse_uninstall(&text)
}

fn parse_uninstall(text: &str) -> Option<PathBuf> {
    let line = text.lines().find(|l| l.contains("UninstallString"))?;
    let value = line.split_once("REG_SZ")?.1.trim().trim_matches('"');
    Path::new(value).parent().map(Path::to_path_buf)
}

fn default_dir() -> PathBuf {
    env_dir("LOCALAPPDATA").unwrap_or_default().join("alsoRE")
}

fn desktop_shortcut() -> Option<PathBuf> {
    let text = quiet(
        "reg",
        &["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders", "/v", "Desktop"],
    )?;
    let raw = text.lines().find(|l| l.contains("Desktop"))?.split_once("REG_")?.1;
    let value = raw.split_once(char::is_whitespace)?.1.trim();
    let profile = std::env::var("USERPROFILE").unwrap_or_default();
    Some(PathBuf::from(value.replace("%USERPROFILE%", &profile)).join("alsoRE.lnk"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    version: &'static str,
    dir: String,
    upgrade: bool,
    running: bool,
    ready: bool,
}

#[tauri::command]
fn info() -> Info {
    let previous = previous_dir();
    let running = quiet("tasklist", &["/FI", "IMAGENAME eq alsoRE.exe", "/NH"]).is_some_and(|t| t.contains(EXE));
    Info {
        version: env!("CARGO_PKG_VERSION"),
        upgrade: previous.is_some(),
        dir: previous.unwrap_or_else(default_dir).to_string_lossy().into_owned(),
        running,
        ready: !PAYLOAD.is_empty(),
    }
}

fn valid_dir(dir: &str) -> bool {
    Path::new(dir).is_absolute() && !dir.contains(['"', '\r', '\n', '*', '?', '<', '>', '|']) && dir.len() < 200
}

fn unpack() -> std::io::Result<PathBuf> {
    use std::io::Write;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("alsore-setup-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let path = dir.join("payload.exe");
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
    file.write_all(PAYLOAD)?;
    Ok(path)
}

fn cleanup(payload: &Path) {
    let _ = std::fs::remove_file(payload);
    if let Some(dir) = payload.parent() {
        let _ = std::fs::remove_dir(dir);
    }
}

fn run_silent(dir: &str, shortcut: bool) -> Result<(), String> {
    if PAYLOAD.is_empty() {
        return Err("this build carries no installer".into());
    }
    if !valid_dir(dir) {
        return Err("choose a normal folder such as C:\\Apps\\alsoRE".into());
    }
    let desktop = desktop_shortcut();
    let had_shortcut = desktop.as_ref().is_some_and(|p| p.exists());
    let payload = unpack().map_err(|e| e.to_string())?;
    let mut command = Command::new(&payload);
    command.arg("/S");
    if Path::new(dir) != previous_dir().unwrap_or_else(default_dir) {
        command.raw_arg(format!("/D={dir}"));
    }
    let status = command.status();
    cleanup(&payload);
    let status = status.map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("the installer stopped with code {}", status.code().unwrap_or(-1)));
    }
    if !shortcut && !had_shortcut {
        if let Some(path) = desktop {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

#[tauri::command]
async fn install(dir: String, shortcut: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || run_silent(&dir, shortcut))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn classic() -> Result<(), String> {
    let payload = unpack().map_err(|e| e.to_string())?;
    Command::new(payload).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn launch(app: tauri::AppHandle, dir: String) -> Result<(), String> {
    let exe = Path::new(&dir).join(EXE);
    Command::new(&exe).spawn().map_err(|e| format!("{}: {e}", exe.display()))?;
    app.exit(0);
    Ok(())
}

fn main() {
    if tauri::webview_version().is_err() {
        let _ = classic();
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![info, install, classic, launch])
        .run(tauri::generate_context!())
        .expect("error while running setup");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_previous_install_folder() {
        let text = "\r\nHKEY_CURRENT_USER\\...\\alsoRE\r\n    UninstallString    REG_SZ    \"C:\\Apps\\alsoRE\\uninstall.exe\"\r\n";
        assert_eq!(parse_uninstall(text), Some(PathBuf::from("C:\\Apps\\alsoRE")));
    }

    #[test]
    fn only_plain_folders_are_accepted() {
        assert!(valid_dir("C:\\Program Files\\alsoRE"));
        for bad in ["alsoRE", "C:\\a\" /X", "C:\\a\nb", "C:\\a|b"] {
            assert!(!valid_dir(bad), "{bad}");
        }
    }
}
