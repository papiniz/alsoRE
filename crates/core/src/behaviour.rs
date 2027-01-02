use base64::Engine;
use re_events::{is_noise_path, Event, FileOp, Status, Tree};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

const MOST_BYTES: u64 = 40_000_000;
const MOST_EVENTS: usize = 80_000;
const ROWS: usize = 2000;

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub phase: String,
    pub elapsed: u64,
    pub total: u64,
    pub findings: Vec<Finding>,
    pub processes: Vec<Process>,
    pub connections: Vec<Connection>,
    pub domains: Vec<String>,
    pub requests: Vec<Request>,
    pub files: Vec<FileRow>,
    pub drops: Vec<Dropped>,
    pub registry: Vec<RegRow>,
    pub tls: Vec<TlsRow>,
    pub persistence: Vec<(String, String)>,
    pub scripts: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Serialize, Debug)]
pub struct Finding {
    pub id: &'static str,
    pub severity: &'static str,
    pub attack: Vec<&'static str>,
    pub evidence: Vec<String>,
}

#[derive(Serialize, Debug)]
pub struct Process {
    pub pid: u32,
    pub ppid: u32,
    pub depth: u32,
    pub image: String,
    pub cmd: String,
    pub decoded: Option<String>,
    pub ended: bool,
}

#[derive(Serialize, Debug)]
pub struct Connection {
    pub process: String,
    pub target: String,
    pub port: u16,
    pub udp: bool,
}

#[derive(Serialize, Debug)]
pub struct Request {
    pub process: String,
    pub method: String,
    pub url: String,
    pub headers: String,
    pub body: String,
    pub size: u64,
    pub ja3: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct TlsRow {
    pub process: String,
    pub ja3: String,
    pub sni: Option<String>,
    pub completed: bool,
}

#[derive(Serialize, Debug)]
pub struct FileRow {
    pub process: String,
    pub op: FileOp,
    pub path: String,
}

#[derive(Serialize, Debug)]
pub struct Dropped {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub program: bool,
    pub saved: bool,
}

#[derive(Serialize, Debug)]
pub struct RegRow {
    pub process: String,
    pub delete: bool,
    pub key: String,
    pub value: String,
    pub data: String,
}

pub fn read_events(path: &Path) -> Vec<Event> {
    let Ok(file) = std::fs::File::open(path) else { return Vec::new() };
    BufReader::new(file.take(MOST_BYTES))
        .split(b'\n')
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_slice(&line).ok())
        .take(MOST_EVENTS)
        .collect()
}

pub fn read_status(path: &Path) -> Status {
    std::fs::read(path)
        .ok()
        .filter(|b| b.len() < 4096)
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn decode_command(cmd: &str) -> Option<String> {
    let mut words = cmd.split_whitespace();
    if !cmd.to_lowercase().contains("powershell") && !cmd.to_lowercase().contains("pwsh") {
        return None;
    }
    while let Some(word) = words.next() {
        let flag = word.trim_start_matches(['-', '/']).to_lowercase();
        if flag.len() < word.len() && !flag.is_empty() && ("encodedcommand".starts_with(&flag) || flag == "ec") {
            let value = words.next()?.trim_matches(['"', '\'']);
            let bytes = base64::engine::general_purpose::STANDARD.decode(value).ok()?;
            let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
            let text = String::from_utf16_lossy(&units);
            return (!text.is_empty()).then(|| text.chars().take(4000).collect());
        }
    }
    None
}

fn own_script(text: &str) -> bool {
    let t = text.trim_start();
    ["{ Set-StrictMode -Version 1;", "$global:?", "Set-Alias -Name", "# Localized"].iter().any(|s| t.starts_with(s))
        || text.contains("ConvertFrom-StringData")
        || text.contains("Copyright (c) Microsoft Corporation")
}

fn own_key(key: &str) -> bool {
    let k = key.to_lowercase();
    ["\\tracing\\", "\\zonemap", "\\systemcertificates\\", "\\wbem\\wdm", "\\internet settings", "\\mui\\stringcachesettings", "\\muicache"]
        .iter()
        .any(|s| k.contains(s))
}

fn windows_traffic(url: &str) -> bool {
    ["msftconnecttest.com", "msftncsi.com", "fs.microsoft.com", "windowsupdate.com", "events.data.microsoft.com", "edge.microsoft.com", "ctldl.windowsupdate", "settings-win.data.microsoft.com"]
        .iter()
        .any(|s| url.contains(s))
}

fn windows_autostart(entry: &str) -> bool {
    entry.starts_with("MicrosoftEdgeAutoLaunch_") && entry.contains(r#""C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe""#)
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

fn short(text: &str, most: usize) -> String {
    let flat = text.replace(['\r', '\n'], " ");
    if flat.chars().count() > most {
        format!("{}…", flat.chars().take(most).collect::<String>())
    } else {
        flat
    }
}

#[derive(Default)]
struct Findings(BTreeMap<&'static str, (&'static str, BTreeSet<&'static str>, Vec<String>)>);

impl Findings {
    fn add(&mut self, id: &'static str, severity: &'static str, attack: &'static str, evidence: String) {
        let entry = self.0.entry(id).or_insert_with(|| (severity, BTreeSet::new(), Vec::new()));
        if !attack.is_empty() {
            entry.1.insert(attack);
        }
        let evidence = short(&evidence, 300);
        if entry.2.len() < 25 && !entry.2.contains(&evidence) {
            entry.2.push(evidence);
        }
    }

    fn into_vec(self) -> Vec<Finding> {
        let mut out: Vec<Finding> = self
            .0
            .into_iter()
            .map(|(id, (severity, attack, evidence))| Finding { id, severity, attack: attack.into_iter().collect(), evidence })
            .collect();
        out.sort_by_key(|f| match f.severity {
            "high" => 0,
            "medium" => 1,
            _ => 2,
        });
        out
    }
}

fn command_findings(cmd: &str, found: &mut Findings) {
    let c = cmd.to_lowercase();
    let has = |parts: &[&str]| parts.iter().all(|p| c.contains(p));
    let rules: [(&[&str], &'static str, &'static str, &'static str); 27] = [
        (&["vssadmin", "delete"], "backups", "high", "T1490"),
        (&["shadowcopy", "delete"], "backups", "high", "T1490"),
        (&["wbadmin", "delete"], "backups", "high", "T1490"),
        (&["bcdedit", "recoveryenabled"], "backups", "high", "T1490"),
        (&["set-mppreference", "-disable"], "defenses", "high", "T1562.001"),
        (&["add-mppreference", "-exclusion"], "defenses", "high", "T1562.001"),
        (&["advfirewall", "state off"], "defenses", "high", "T1562.004"),
        (&["sc ", "stop", "windefend"], "defenses", "high", "T1562.001"),
        (&["wevtutil", " cl "], "logs", "high", "T1070.001"),
        (&["clear-eventlog"], "logs", "high", "T1070.001"),
        (&["net", " user ", "/add"], "account", "high", "T1136.001"),
        (&["new-localuser"], "account", "high", "T1136.001"),
        (&["schtasks", "/create"], "scheduled", "medium", "T1053.005"),
        (&["certutil", "-urlcache"], "download", "medium", "T1105"),
        (&["bitsadmin", "/transfer"], "download", "medium", "T1105"),
        (&["invoke-webrequest", "-outfile"], "download", "medium", "T1105"),
        (&["downloadstring"], "download", "medium", "T1105"),
        (&["downloadfile"], "download", "medium", "T1105"),
        (&["curl", "http", " -o"], "download", "medium", "T1105"),
        (&["mshta", "http"], "download", "medium", "T1218.005"),
        (&["regsvr32", "/i:http"], "download", "medium", "T1218.010"),
        (&["whoami"], "discovery", "low", "T1033"),
        (&["systeminfo"], "discovery", "low", "T1082"),
        (&["tasklist"], "discovery", "low", "T1057"),
        (&["ipconfig"], "discovery", "low", "T1016"),
        (&["net view"], "discovery", "low", "T1135"),
        (&["nltest"], "discovery", "low", "T1482"),
    ];
    for (parts, id, severity, attack) in rules {
        if has(parts) {
            found.add(id, severity, attack, cmd.to_string());
        }
    }
}

const VM_QUERIES: [&str; 7] = ["win32_computersystem", "win32_bios", "win32_diskdrive", "win32_videocontroller", "win32_baseboard", "msacpi_thermalzonetemperature", "win32_fan"];

pub fn build(events: &[Event]) -> Report {
    let tree = Tree::of(events);
    let mut report = Report::default();
    let mut found = Findings::default();
    let mut names: HashMap<u32, String> = HashMap::new();
    let mut parents: HashMap<u32, u32> = HashMap::new();
    let mut sample = 0;
    let mut sample_path = String::new();
    let mut ports: HashMap<u16, u32> = HashMap::new();
    for e in events {
        match e {
            Event::Process { pid, ppid, image, .. } => {
                names.insert(*pid, image.clone());
                parents.insert(*pid, *ppid);
            }
            Event::Connect { pid, local, udp: false, .. } if *local != 0 => {
                ports.insert(*local, *pid);
            }
            Event::Sample { pid, .. } => sample = *pid,
            _ => {}
        }
    }
    let name = |pid: u32| match names.get(&pid) {
        Some(n) => format!("{n} ({pid})"),
        None => format!("PID {pid}"),
    };
    let mine = |pid: u32| tree.has(pid);

    let mut hosts: HashMap<u16, String> = HashMap::new();
    let mut tls_by_port: HashMap<u16, String> = HashMap::new();
    for e in events {
        if let Event::Http { from, url, .. } = e {
            let host = url.split("//").nth(1).unwrap_or(url).split('/').next().unwrap_or_default();
            hosts.insert(*from, host.to_string());
        }
        if let Event::Tls { from, ja3, completed: true, .. } = e {
            if !ja3.is_empty() {
                tls_by_port.insert(*from, ja3.clone());
            }
        }
    }

    let etw_processes: BTreeSet<u32> = events.iter().filter_map(|e| if let Event::Process { pid, .. } = e { Some(*pid) } else { None }).collect();
    let mut seen_connections = BTreeSet::new();
    let mut seen_files = BTreeSet::new();
    let mut seen_scripts = BTreeSet::new();
    let mut domains = BTreeSet::new();
    let mut dropped_programs: Vec<String> = Vec::new();
    let mut extensions: HashMap<String, usize> = HashMap::new();

    for e in events {
        match e {
            Event::Process { pid, ppid, image, cmd, .. } if mine(*pid) => {
                if *pid == sample {
                    sample_path = cmd.clone();
                }
                if image.eq_ignore_ascii_case("conhost.exe") {
                    continue;
                }
                let decoded = decode_command(cmd);
                if let Some(script) = &decoded {
                    found.add("encoded", "high", "T1027", script.clone());
                    found.add("encoded", "high", "T1059.001", script.clone());
                    command_findings(script, &mut found);
                }
                command_findings(cmd, &mut found);
                let mut depth = 0;
                let mut at = *pid;
                while depth < 12 {
                    match parents.get(&at) {
                        Some(parent) if mine(*parent) && *parent != at => at = *parent,
                        _ => break,
                    }
                    depth += 1;
                }
                if report.processes.len() < ROWS {
                    report.processes.push(Process { pid: *pid, ppid: *ppid, depth, image: image.clone(), cmd: cmd.clone(), decoded, ended: false });
                }
            }
            Event::Inject { pid, target, .. } if mine(*pid) && parents.get(target) != Some(pid) => {
                found.add("injection", "high", "T1055", format!("{} → {}", name(*pid), name(*target)));
            }
            Event::Connect { pid, ip, port, udp, local, .. } if mine(*pid) => {
                let multicast = ip.parse::<std::net::IpAddr>().is_ok_and(|a| a.is_multicast());
                if *port == 53 || *port == 0 || multicast {
                    continue;
                }
                let target = if ip == "10.77.0.2" { hosts.get(local).cloned().unwrap_or_else(|| "(sandbox)".into()) } else { ip.clone() };
                if ip != "10.77.0.2" {
                    found.add("contacted", "medium", "T1071", format!("{ip}:{port}"));
                }
                if seen_connections.insert((*pid, target.clone(), *port, *udp)) && report.connections.len() < ROWS {
                    report.connections.push(Connection { process: name(*pid), target, port: *port, udp: *udp });
                }
            }
            Event::Dns { pid, name: domain, .. } if mine(*pid) => {
                let local = !domain.contains('.') || domain.starts_with("..") || domain.ends_with(".localmachine");
                if !local && domains.insert(domain.clone()) {
                    found.add("contacted", "medium", "T1071.004", domain.clone());
                }
            }
            Event::Tls { from, ja3, sni, completed, .. }
                if ports.get(from).map_or(!sni.as_deref().is_some_and(windows_traffic), |p| mine(*p)) =>
            {
                let pid = ports.get(from).copied();
                if !completed {
                    let where_ = sni.clone().unwrap_or_else(|| "an unnamed address".into());
                    found.add("pinning", "medium", "", format!("{where_}: JA3 {ja3}"));
                }
                if let Some(host) = sni.clone() {
                    if domains.insert(host.clone()) {
                        found.add("contacted", "medium", "T1071.004", host);
                    }
                }
                if report.tls.len() < ROWS {
                    report.tls.push(TlsRow { process: pid.map(name).unwrap_or_default(), ja3: ja3.clone(), sni: sni.clone(), completed: *completed });
                }
            }
            Event::Hit { from, label, how, .. } => {
                let pid = ports.get(from).copied();
                if pid.is_some_and(|p| !mine(p)) {
                    continue;
                }
                let evidence = format!("{label} ({how}): {}", pid.map(name).unwrap_or_default());
                found.add("stolen", "high", "T1041", evidence.clone());
                found.add("stolen", "high", "T1555", evidence);
            }
            Event::Clipboard { before, after, .. } => {
                let evidence = format!("{before} → {after}");
                found.add("clipper", "high", "T1115", evidence.clone());
                found.add("clipper", "high", "T1565.002", evidence);
            }
            Event::Http { from, method, url, headers, body, size, .. } => {
                let pid = ports.get(from).copied();
                if pid.map_or(windows_traffic(url), |p| !mine(p)) {
                    continue;
                }
                if *size > 0 {
                    found.add("sent", "high", "T1041", format!("{method} {url} ({size} B): {}", short(body, 160)));
                } else {
                    found.add("contacted", "medium", "T1071.001", format!("{method} {url}"));
                }
                if report.requests.len() < ROWS {
                    report.requests.push(Request {
                        process: pid.map(name).unwrap_or_default(),
                        method: method.clone(),
                        url: url.clone(),
                        headers: headers.clone(),
                        body: body.clone(),
                        size: *size,
                        ja3: tls_by_port.get(from).cloned(),
                    });
                }
            }
            Event::Raw { from, ip, port, data, size, .. } => {
                let pid = ports.get(from).copied();
                if pid.is_some_and(|p| !mine(p)) {
                    continue;
                }
                found.add("sent", "high", "T1095", format!("{ip}:{port} ({size} B): {}", short(data, 160)));
                if report.requests.len() < ROWS {
                    report.requests.push(Request {
                        process: pid.map(name).unwrap_or_default(),
                        method: "TCP".into(),
                        url: format!("{ip}:{port}"),
                        headers: String::new(),
                        body: data.clone(),
                        size: *size,
                        ja3: tls_by_port.get(from).cloned(),
                    });
                }
            }
            Event::File { pid, op, path, .. } if mine(*pid) && !is_noise_path(path) => {
                if *op == FileOp::Read {
                    found.add("secrets", "high", "T1555.003", format!("{}: {path}", name(*pid)));
                }
                if *op == FileOp::Delete && sample_path.to_lowercase().contains(&file_name(path).to_lowercase()) && path.to_lowercase().contains("\\downloads\\") {
                    found.add("selfdelete", "high", "T1070.004", format!("{}: {path}", name(*pid)));
                }
                if matches!(op, FileOp::Rename | FileOp::Create) && path.to_lowercase().contains("\\users\\") && !path.to_lowercase().contains("\\appdata\\") {
                    if let Some((_, extension)) = file_name(path).rsplit_once('.') {
                        *extensions.entry(extension.to_lowercase()).or_default() += 1;
                    }
                }
                if seen_files.insert((*pid, *op, path.clone())) && report.files.len() < ROWS {
                    report.files.push(FileRow { process: name(*pid), op: *op, path: path.clone() });
                }
            }
            Event::Reg { pid, delete, key, value, data, .. } if mine(*pid) => {
                if data == "(opened)" {
                    found.add("vmcheck", "medium", "T1497.001", key.clone());
                    continue;
                }
                if key.is_empty() || own_key(key) {
                    continue;
                }
                if value.eq_ignore_ascii_case("DisableAntiSpyware") || value.eq_ignore_ascii_case("DisableRealtimeMonitoring") {
                    found.add("defenses", "high", "T1562.001", format!("{key}\\{value}"));
                }
                if report.registry.len() < ROWS {
                    let key = key.replace("\\REGISTRY\\MACHINE", "HKLM").replace("\\REGISTRY\\USER", "HKU");
                    report.registry.push(RegRow { process: name(*pid), delete: *delete, key, value: value.clone(), data: data.clone() });
                }
            }
            Event::Script { pid, text, .. } if mine(*pid) && !own_script(text) => {
                for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
                    command_findings(line.trim(), &mut found);
                }
                if seen_scripts.insert(text.clone()) && report.scripts.len() < 200 {
                    report.scripts.push(text.clone());
                }
            }
            Event::Wmi { pid, query, .. } if mine(*pid) => {
                let q = query.to_lowercase();
                if VM_QUERIES.iter().any(|v| q.contains(v)) {
                    found.add("vmcheck", "medium", "T1497.001", format!("{}: {}", name(*pid), query.trim_start_matches("Start ")));
                }
            }
            Event::Drop { path, size, sha256, program, saved, .. } if !is_noise_path(path) => {
                if *program {
                    dropped_programs.push(path.clone());
                }
                if report.drops.len() < ROWS {
                    report.drops.push(Dropped { path: path.clone(), size: *size, sha256: sha256.clone(), program: *program, saved: *saved });
                }
            }
            Event::Persist { place, entry, .. } if !windows_autostart(entry) => {
                let p = place.to_lowercase();
                let attack = if p.contains("\\services") {
                    "T1543.003"
                } else if p.contains("\\tasks") {
                    "T1053.005"
                } else if p.contains("image file execution") {
                    "T1546.012"
                } else if p.contains("winlogon") {
                    "T1547.004"
                } else if p.contains("defender") {
                    "T1562.001"
                } else {
                    "T1547.001"
                };
                found.add("persistence", "high", attack, format!("{place}: {entry}"));
                report.persistence.push((place.clone(), entry.clone()));
            }
            Event::Kernel { pid, ppid, image, .. } if mine(*ppid) && !etw_processes.contains(pid) => {
                found.add("hidden", "medium", "T1562.006", format!("{image} ({pid})"));
            }
            Event::Driver { path, .. } => {
                found.add("driver", "high", "T1543.003", path.clone());
                found.add("driver", "high", "T1014", path.clone());
            }
            Event::Note { text, .. } if report.notes.len() < 20 => report.notes.push(text.clone()),
            _ => {}
        }
    }

    for e in events {
        if let Event::Exit { pid, .. } = e {
            if let Some(p) = report.processes.iter_mut().find(|p| p.pid == *pid) {
                p.ended = true;
            }
        }
    }
    for path in dropped_programs {
        let ran = report.processes.iter().any(|p| p.image.eq_ignore_ascii_case(file_name(&path)));
        found.add("dropped", if ran { "high" } else { "medium" }, "T1105", if ran { format!("{path} (started)") } else { path });
    }
    for (extension, count) in extensions {
        if count >= 20 && !["txt", "jpg", "png", "pdf", "docx", "xlsx", "log", "tmp"].contains(&extension.as_str()) {
            found.add("encryption", "high", "T1486", format!("{count} × .{extension}"));
        }
    }
    report.domains = domains.into_iter().collect();
    report.findings = found.into_vec();
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, ppid: u32, image: &str, cmd: &str) -> Event {
        Event::Process { ms: 0, pid, ppid, image: image.into(), cmd: cmd.into() }
    }

    fn http(from: u16, url: &str, body: &str) -> Event {
        Event::Http { ms: 0, pid: 0, from, tls: true, method: "POST".into(), url: url.into(), headers: String::new(), body: body.into(), size: body.len() as u64 }
    }

    #[test]
    fn reports_what_matters_about_the_sample_only() {
        let encoded = "cG93ZXJzaGVsbCAtZW5jIGR3Qm9BRzhBWVFCdEFHa0E=";
        assert_eq!(decode_command("powershell -NoP -enc dwBoAG8AYQBtAGkA").as_deref(), Some("whoami"));
        assert_eq!(decode_command("powershell -ExecutionPolicy Bypass -File a.ps1"), None);
        assert_eq!(decode_command(&format!("cmd -e {encoded}")), None);
        let events = vec![
            Event::Sample { ms: 0, pid: 100 },
            process(100, 7, "a.exe", r#""C:\Users\u\Downloads\a.exe""#),
            process(101, 100, "cmd.exe", "cmd /c vssadmin delete shadows /all"),
            process(900, 4, "svchost.exe", "svchost -k netsvcs"),
            Event::Connect { ms: 0, pid: 100, ip: "10.77.0.2".into(), port: 443, udp: false, local: 5000 },
            Event::Connect { ms: 0, pid: 900, ip: "10.77.0.2".into(), port: 80, udp: false, local: 5001 },
            Event::Connect { ms: 0, pid: 101, ip: "203.0.113.5".into(), port: 4444, udp: false, local: 5002 },
            Event::Hit { ms: 0, from: 5000, label: "wallet-seed".into(), how: "base64".into() },
            Event::Hit { ms: 0, from: 5001, label: "discord-token".into(), how: "plain".into() },
            Event::Clipboard { ms: 0, before: "bc1qaaaa".into(), after: "bc1qbbbb".into() },
            Event::Tls { ms: 0, from: 5000, ja3: "abc123".into(), sni: Some("c2.example".into()), completed: true },
            Event::Tls { ms: 0, from: 5002, ja3: "def456".into(), sni: Some("pin.example".into()), completed: false },
            http(5000, "https://c2.example/gate", "id=1"),
            http(5001, "http://other.example/x", "noise"),
            http(6000, "http://www.msftconnecttest.com/connecttest.txt", ""),
            Event::Persist { ms: 0, place: r"HKCU\...\Run".into(), entry: "x = a.exe".into() },
            Event::File { ms: 0, pid: 100, op: FileOp::Delete, path: r"C:\Users\u\Downloads\a.exe".into() },
            Event::File { ms: 0, pid: 900, op: FileOp::Write, path: r"C:\Windows\x".into() },
        ];
        let report = build(&events);
        let ids: Vec<_> = report.findings.iter().map(|f| (f.id, f.severity)).collect();
        for expected in [("backups", "high"), ("persistence", "high"), ("sent", "high"), ("selfdelete", "high"), ("contacted", "medium"), ("pinning", "medium"), ("stolen", "high"), ("clipper", "high")] {
            assert!(ids.contains(&expected), "{expected:?} in {ids:?}");
        }
        assert_eq!(report.requests.len(), 1);
        assert_eq!(report.requests[0].process, "a.exe (100)");
        assert_eq!(report.requests[0].ja3.as_deref(), Some("abc123"));
        assert!(report.domains.contains(&"pin.example".to_string()));
        assert_eq!(report.tls.len(), 2);
        let stolen = report.findings.iter().find(|f| f.id == "stolen").unwrap();
        assert_eq!(stolen.evidence, ["wallet-seed (base64): a.exe (100)"], "a hit from a process outside the sample is left out");
        assert_eq!(stolen.attack, ["T1041", "T1555"]);
        assert_eq!(report.processes.iter().map(|p| (p.pid, p.depth)).collect::<Vec<_>>(), [(100, 0), (101, 1)]);
        assert_eq!(report.connections[0].target, "c2.example");
        assert_eq!(report.files.len(), 1);
        assert_eq!(report.findings[0].severity, "high");
    }

    #[test]
    fn the_kernel_sees_what_user_mode_tracing_missed() {
        let events = vec![
            Event::Sample { ms: 0, pid: 100 },
            Event::Process { ms: 1, pid: 100, ppid: 4, image: "a.exe".into(), cmd: "a.exe".into() },
            Event::Process { ms: 2, pid: 101, ppid: 100, image: "seen.exe".into(), cmd: "seen.exe".into() },
            Event::Kernel { ms: 2, pid: 101, ppid: 100, image: "seen.exe".into() },
            Event::Kernel { ms: 3, pid: 102, ppid: 100, image: r"C:\x\ghost.exe".into() },
            Event::Driver { ms: 4, path: r"C:\Windows\System32\drivers\evil.sys".into() },
        ];
        let report = build(&events);
        let hidden = report.findings.iter().find(|f| f.id == "hidden").expect("hidden process");
        assert_eq!(hidden.evidence, [r"C:\x\ghost.exe (102)"]);
        assert_eq!(hidden.attack, ["T1562.006"]);
        let driver = report.findings.iter().find(|f| f.id == "driver").expect("driver");
        assert_eq!(driver.attack, ["T1014", "T1543.003"]);
    }

    #[test]
    fn survives_a_damaged_log() {
        let dir = crate::paths::temp_env("behaviour").home;
        let log = dir.join("events.jsonl");
        std::fs::write(&log, b"{\"t\":\"sample\",\"ms\":1,\"pid\":5}\nnot json\n\xff\xfe\n{\"t\":\"unknown\"}\n{\"t\":\"note\",\"ms\":2,\"text\":\"hi\"}\n").unwrap();
        let events = read_events(&log);
        assert_eq!(events.len(), 2);
        assert_eq!(build(&events).notes, ["hi"]);
        assert_eq!(read_status(&dir.join("missing")).phase, "");
    }
}
