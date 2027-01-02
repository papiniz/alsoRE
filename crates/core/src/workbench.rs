use crate::{behaviour, proc, toolplugins, triage, Env};
use anyhow::{bail, Context, Result};
use re_events::Config;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Debug)]
pub struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    #[serde(skip)]
    pub exe: PathBuf,
    pub runs: bool,
}

fn ida_exe() -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .flat_map(|root| std::fs::read_dir(root).into_iter().flatten().flatten())
        .filter(|e| e.file_name().to_string_lossy().to_ascii_lowercase().starts_with("ida"))
        .map(|e| e.path().join("ida.exe"))
        .filter(|p| p.is_file())
        .collect();
    found.sort();
    found.pop()
}

pub fn tools(env: &Env) -> Result<Vec<Tool>> {
    let hosts = toolplugins::hosts(env)?;
    let mut out = Vec::new();
    let mut add = |id, name, exe: Option<PathBuf>, runs| {
        if let Some(exe) = exe.filter(|p| p.symlink_metadata().is_ok()) {
            out.push(Tool { id, name, exe, runs });
        }
    };
    add("ida", "IDA", ida_exe(), false);
    let ghidra = hosts["ghidra"].dir.as_ref().and_then(|d| d.parent()?.parent().map(|g| g.join("ghidraRun.bat")));
    add("ghidra", "Ghidra", ghidra, false);
    let release = hosts["x64dbg"].dir.clone();
    add("x64dbg", "x64dbg", release.as_ref().map(|r| r.join("x96dbg.exe")), true);
    add("die", "Detect It Easy", proc::which("die"), false);
    add("pe-bear", "PE-bear", proc::which("PE-bear"), false);
    add("cutter", "Cutter", proc::which("cutter"), false);
    add("imhex", "ImHex", Some(PathBuf::from("C:/Program Files/ImHex/imhex-gui.exe")), false);
    Ok(out)
}

pub fn open(env: &Env, tool: &str, file: &Path) -> Result<()> {
    if !file.is_file() {
        bail!("the file is no longer there");
    }
    let tool = tools(env)?.into_iter().find(|t| t.id == tool).context("that tool was not found")?;
    let mut command = std::process::Command::new(&tool.exe);
    if tool.id != "ghidra" {
        command.arg(file);
    }
    if let Some(dir) = tool.exe.parent() {
        command.current_dir(dir);
    }
    command.spawn().with_context(|| format!("cannot start {}", tool.name))?;
    Ok(())
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn sandbox_config(sample_dir: &Path, tools: &[(String, PathBuf)]) -> String {
    let mapped = |host: &Path, inside: &str| {
        format!(
            "    <MappedFolder>\n      <HostFolder>{}</HostFolder>\n      <SandboxFolder>{}</SandboxFolder>\n      <ReadOnly>true</ReadOnly>\n    </MappedFolder>\n",
            xml(&host.to_string_lossy()),
            xml(inside)
        )
    };
    let mut folders = mapped(sample_dir, "C:\\Sample");
    for (name, dir) in tools {
        folders.push_str(&mapped(dir, &format!("C:\\ToolsReadOnly\\{name}")));
    }
    let logon = if tools.is_empty() {
        "explorer.exe C:\\Sample".to_string()
    } else {
        "cmd.exe /c \"xcopy /e /i /q /y C:\\ToolsReadOnly C:\\Tools &amp; explorer.exe C:\\Tools &amp; explorer.exe C:\\Sample\"".to_string()
    };
    format!(
        "<Configuration>\n  <Networking>Disable</Networking>\n  <ClipboardRedirection>Disable</ClipboardRedirection>\n  <VGpu>Disable</VGpu>\n  <AudioInput>Disable</AudioInput>\n  <VideoInput>Disable</VideoInput>\n  <PrinterRedirection>Disable</PrinterRedirection>\n  <ProtectedClient>Enable</ProtectedClient>\n  <MappedFolders>\n{folders}  </MappedFolders>\n  <LogonCommand>\n    <Command>{logon}</Command>\n  </LogonCommand>\n</Configuration>\n"
    )
}

fn sandbox_exe() -> PathBuf {
    let windows = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| "C:/Windows".into());
    windows.join("System32").join("WindowsSandbox.exe")
}

#[derive(Serialize, Clone, Debug)]
pub struct SandboxInfo {
    pub available: bool,
    pub tools: Vec<(&'static str, &'static str)>,
}

fn portable_tools(env: &Env) -> Result<Vec<(&'static str, &'static str, PathBuf)>> {
    let folder = |exe: Option<PathBuf>| exe.and_then(|e| e.parent().map(Path::to_path_buf)).filter(|d| d.is_dir());
    let mut out = Vec::new();
    if let Some(dir) = toolplugins::hosts(env)?["x64dbg"].dir.clone() {
        out.push(("x64dbg", "x64dbg", dir));
    }
    if let Some(dir) = folder(proc::which("die")) {
        out.push(("die", "Detect It Easy", dir));
    }
    if let Some(dir) = folder(proc::which("PE-bear")) {
        out.push(("pe-bear", "PE-bear", dir));
    }
    Ok(out)
}

pub fn sandbox_info(env: &Env) -> Result<SandboxInfo> {
    Ok(SandboxInfo {
        available: sandbox_exe().is_file(),
        tools: portable_tools(env)?.into_iter().map(|(id, name, _)| (id, name)).collect(),
    })
}

pub fn prepare_sandbox(env: &Env, file: &Path, wanted: &[String]) -> Result<PathBuf> {
    let name = file.file_name().context("no file name")?;
    let root = env.data.join("sandbox").join(chrono::Utc::now().timestamp_millis().to_string());
    let sample = root.join("sample");
    std::fs::create_dir_all(&sample)?;
    std::fs::copy(file, sample.join(name)).context("cannot copy the file (antivirus may have blocked it)")?;
    let tools: Vec<(String, PathBuf)> = portable_tools(env)?
        .into_iter()
        .filter(|(id, _, _)| wanted.iter().any(|w| w == id))
        .map(|(id, _, dir)| (id.to_string(), dir))
        .collect();
    let config = root.join("analysis.wsb");
    std::fs::write(&config, sandbox_config(&sample, &tools))?;
    Ok(config)
}

pub fn start_sandbox(env: &Env, file: &Path, wanted: &[String]) -> Result<()> {
    let exe = sandbox_exe();
    if !exe.is_file() {
        bail!("sandbox-disabled");
    }
    let config = prepare_sandbox(env, file, wanted)?;
    std::process::Command::new(exe).arg(config).spawn().context("cannot start Windows Sandbox")?;
    Ok(())
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MonitorOptions {
    pub seconds: u64,
    pub fake_network: bool,
    pub hide_vm: bool,
    #[serde(default)]
    pub kernel: bool,
    #[serde(default = "default_profile")]
    pub profile: String,
}

fn default_profile() -> String {
    "all".into()
}

pub const DRIVER_FILES: [&str; 3] = ["alsore_mon.sys", "alsore_mon.inf", "alsore_mon.cat"];

pub fn kernel_folder(env: &Env) -> PathBuf {
    env.data.join("drivers").join("alsore-mon")
}

pub fn kernel_ready(env: &Env) -> bool {
    DRIVER_FILES.iter().all(|f| kernel_folder(env).join(f).is_file())
}

pub fn monitor_config(root: &Path, agent: &str, options: &MonitorOptions) -> String {
    let mapped = |folder: &str, inside: &str, read_only: bool| {
        format!(
            "    <MappedFolder>\n      <HostFolder>{}</HostFolder>\n      <SandboxFolder>{inside}</SandboxFolder>\n      <ReadOnly>{read_only}</ReadOnly>\n    </MappedFolder>\n",
            xml(&root.join(folder).to_string_lossy()),
        )
    };
    let folders = [
        mapped("sample", "C:\\Sample", true),
        mapped("bin", "C:\\ProgramData\\drv", true),
        mapped("data", "C:\\ProgramData\\drvdata", false),
    ]
    .concat();
    let network = if options.fake_network { "Disable" } else { "Enable" };
    format!(
        "<Configuration>\n  <Networking>{network}</Networking>\n  <MemoryInMB>8192</MemoryInMB>\n  <ClipboardRedirection>Disable</ClipboardRedirection>\n  <VGpu>Disable</VGpu>\n  <AudioInput>Disable</AudioInput>\n  <VideoInput>Disable</VideoInput>\n  <PrinterRedirection>Disable</PrinterRedirection>\n  <ProtectedClient>Enable</ProtectedClient>\n  <MappedFolders>\n{folders}  </MappedFolders>\n  <LogonCommand>\n    <Command>C:\\ProgramData\\drv\\{agent} C:\\ProgramData\\drv\\config.json C:\\ProgramData\\drvdata</Command>\n  </LogonCommand>\n</Configuration>\n"
    )
}

pub fn prepare_monitor(env: &Env, file: &Path, agent: &Path, options: &MonitorOptions) -> Result<(String, PathBuf)> {
    let name = file.file_name().context("no file name")?.to_string_lossy().into_owned();
    if !agent.is_file() {
        bail!("the sandbox monitor is missing from this installation");
    }
    let stamp = chrono::Utc::now().timestamp_millis();
    let id = stamp.to_string();
    let root = env.data.join("sandbox").join(&id);
    for folder in ["sample", "bin", "data"] {
        std::fs::create_dir_all(root.join(folder))?;
    }
    std::fs::copy(file, root.join("sample").join(&name)).context("cannot copy the file (antivirus may have blocked it)")?;
    if options.kernel {
        if !kernel_ready(env) {
            bail!("driver-missing");
        }
        let target = root.join("bin").join("kernel");
        std::fs::create_dir_all(&target)?;
        for f in DRIVER_FILES {
            std::fs::copy(kernel_folder(env).join(f), target.join(f))?;
        }
    }
    let disguised = format!("svc-{:04x}.exe", stamp % 0x10000);
    std::fs::copy(agent, root.join("bin").join(&disguised))?;
    let addresses = triage::analyze(file)
        .map(|r| {
            r.strings
                .iter()
                .filter(|s| s.kind == "ip" || s.kind == "url")
                .flat_map(|s| s.value.split(|c: char| !(c.is_ascii_digit() || c == '.')))
                .filter(|a| a.parse::<std::net::Ipv4Addr>().is_ok())
                .map(String::from)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .take(100)
                .collect()
        })
        .unwrap_or_default();
    let config = Config {
        sample: format!("C:\\Sample\\{name}"),
        seconds: options.seconds.clamp(20, 1800),
        fake_network: options.fake_network,
        hide_vm: options.hide_vm,
        kernel: options.kernel,
        profile: if ["none", "office", "developer", "crypto", "gamer", "all"].contains(&options.profile.as_str()) { options.profile.clone() } else { "all".into() },
        addresses,
    };
    std::fs::write(root.join("bin").join("config.json"), serde_json::to_string(&config)?)?;
    let wsb = root.join("analysis.wsb");
    std::fs::write(&wsb, monitor_config(&root, &disguised, options))?;
    Ok((id, wsb))
}

pub fn start_monitor(env: &Env, file: &Path, agent: &Path, options: &MonitorOptions) -> Result<String> {
    let exe = sandbox_exe();
    if !exe.is_file() {
        bail!("sandbox-disabled");
    }
    let (id, config) = prepare_monitor(env, file, agent, options)?;
    std::process::Command::new(exe).arg(config).spawn().context("cannot start Windows Sandbox")?;
    Ok(id)
}

fn run_dir(env: &Env, id: &str) -> Result<PathBuf> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        bail!("unknown run");
    }
    Ok(env.data.join("sandbox").join(id))
}

pub fn monitor_report(env: &Env, id: &str) -> Result<behaviour::Report> {
    let data = run_dir(env, id)?.join("data");
    let mut report = behaviour::build(&behaviour::read_events(&data.join("events.jsonl")));
    let status = behaviour::read_status(&data.join("status.json"));
    report.phase = if status.phase.is_empty() { "starting".into() } else { status.phase };
    report.elapsed = status.elapsed;
    report.total = status.total;
    Ok(report)
}

pub fn monitor_stop(env: &Env, id: &str) -> Result<()> {
    std::fs::write(run_dir(env, id)?.join("data").join("stop"), "")?;
    Ok(())
}

pub fn monitor_folder(env: &Env, id: &str) -> Result<PathBuf> {
    Ok(run_dir(env, id)?.join("data"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_has_no_network_and_only_read_only_folders() {
        let env = crate::paths::temp_env("sandbox");
        let file = env.home.join("s&mple.bin");
        std::fs::write(&file, "x").unwrap();
        let path = prepare_sandbox(&env, &file, &[]).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("<Networking>Disable</Networking>"));
        assert!(text.contains("<ClipboardRedirection>Disable</ClipboardRedirection>"));
        assert_eq!(text.matches("<ReadOnly>true</ReadOnly>").count(), text.matches("<MappedFolder>").count());
        assert!(path.parent().unwrap().join("sample/s&mple.bin").is_file());
        let with_tools = sandbox_config(Path::new("C:/a&b"), &[("x64dbg".into(), PathBuf::from("C:/t"))]);
        assert!(with_tools.contains("C:/a&amp;b") && with_tools.contains("C:\\ToolsReadOnly\\x64dbg"));
    }

    #[test]
    fn a_watched_run_maps_only_the_log_folder_writable() {
        let env = crate::paths::temp_env("monitor");
        let file = env.home.join("bad.exe");
        std::fs::write(&file, "see 203.0.113.9 and http://198.51.100.4/x").unwrap();
        let agent = env.home.join("agent.exe");
        std::fs::write(&agent, "MZ").unwrap();
        let options = MonitorOptions { seconds: 5, fake_network: true, hide_vm: true, kernel: false, profile: "crypto".into() };
        let (id, wsb) = prepare_monitor(&env, &file, &agent, &options).unwrap();
        let text = std::fs::read_to_string(&wsb).unwrap();
        assert!(text.contains("<Networking>Disable</Networking>"));
        assert_eq!(text.matches("<ReadOnly>true</ReadOnly>").count(), 2);
        assert_eq!(text.matches("<ReadOnly>false</ReadOnly>").count(), 1);
        let config: Config = serde_json::from_str(&std::fs::read_to_string(wsb.parent().unwrap().join("bin/config.json")).unwrap()).unwrap();
        assert_eq!((config.seconds, config.sample.as_str(), config.profile.as_str()), (20, "C:\\Sample\\bad.exe", "crypto"));
        assert!(config.addresses.contains(&"203.0.113.9".to_string()), "{:?}", config.addresses);
        assert_eq!(monitor_report(&env, &id).unwrap().phase, "starting");
        monitor_stop(&env, &id).unwrap();
        assert!(monitor_report(&env, "..").is_err() && monitor_folder(&env, "a/b").is_err());
    }
    #[test]
    fn kernel_monitoring_needs_the_signed_driver_package() {
        let env = crate::paths::temp_env("kernel");
        let file = env.home.join("bad.exe");
        std::fs::write(&file, "x").unwrap();
        let agent = env.home.join("agent.exe");
        std::fs::write(&agent, "MZ").unwrap();
        let options = MonitorOptions { seconds: 30, fake_network: true, hide_vm: true, kernel: true, profile: "none".into() };
        assert_eq!(prepare_monitor(&env, &file, &agent, &options).unwrap_err().to_string(), "driver-missing");
        assert!(!kernel_ready(&env));
        std::fs::create_dir_all(kernel_folder(&env)).unwrap();
        for f in DRIVER_FILES {
            std::fs::write(kernel_folder(&env).join(f), f).unwrap();
        }
        assert!(kernel_ready(&env));
        let (_, wsb) = prepare_monitor(&env, &file, &agent, &options).unwrap();
        let bin = wsb.parent().unwrap().join("bin");
        assert!(DRIVER_FILES.iter().all(|f| bin.join("kernel").join(f).is_file()));
        let config: Config = serde_json::from_str(&std::fs::read_to_string(bin.join("config.json")).unwrap()).unwrap();
        assert!(config.kernel);
    }
}
