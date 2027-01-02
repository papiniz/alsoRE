use anyhow::{bail, Context, Result};
use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_MULTI_SZ};
use winreg::{RegKey, RegValue, HKEY};

const NO_WINDOW: u32 = 0x0800_0000;
const COMPUTER: &str = "DESKTOP-7QK2M4P";

pub fn run(program: &str, args: &[&str]) -> Result<()> {
    let out = Command::new(program).args(args).creation_flags(NO_WINDOW).output().with_context(|| format!("cannot start {program}"))?;
    if !out.status.success() {
        bail!("{program} failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

pub fn network(work: &Path, address: Ipv4Addr, mac: &str) -> Result<String> {
    let script = work.join("net.ps1");
    let result = work.join("net.txt");
    std::fs::write(&script, include_str!("loopback.ps1"))?;
    run(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", &script.to_string_lossy(), "-Address", &address.to_string(), "-Mac", mac, "-Result", &result.to_string_lossy()],
    )?;
    let index = std::fs::read_to_string(&result).context("the network was not set up")?;
    let _ = std::fs::remove_file(script);
    let _ = std::fs::remove_file(result);
    Ok(index.trim().to_string())
}

pub fn claim(interface: &str, ip: Ipv4Addr) -> Result<()> {
    run("netsh", &["interface", "ipv4", "add", "address", interface, &ip.to_string(), "255.255.255.255", "store=active"])
}

pub fn is_public(ip: Ipv4Addr) -> bool {
    !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_multicast() || ip.is_broadcast() || ip.octets()[0] == 0)
}

pub fn audit_connections() -> Result<()> {
    run("wevtutil", &["sl", "Security", "/ms:134217728"])?;
    run("auditpol", &["/set", "/subcategory:{0CCE9226-69AE-11D9-BED3-505054503030}", "/success:enable", "/failure:enable"])
}

#[derive(Debug, PartialEq)]
pub struct Connection {
    pub pid: u32,
    pub ip: String,
    pub port: u16,
    pub local: u16,
    pub udp: bool,
}

fn field<'a>(event: &'a str, start: &str) -> Option<&'a str> {
    let rest = &event[event.find(start)? + start.len()..];
    Some(&rest[..rest.find('<')?])
}

pub fn parse_connections(xml: &str) -> (Vec<Connection>, u64) {
    let mut out = Vec::new();
    let mut newest = 0;
    for event in xml.split("<Event ").skip(1) {
        let data = |name: &str| field(event, &format!("<Data Name='{name}'>"));
        newest = newest.max(field(event, "<EventRecordID>").and_then(|v| v.parse().ok()).unwrap_or(0));
        if data("Direction") != Some("%%14593") {
            continue;
        }
        let parsed = || {
            Some(Connection {
                pid: data("ProcessId")?.parse().ok()?,
                ip: data("DestAddress")?.to_string(),
                port: data("DestPort")?.parse().ok()?,
                local: data("SourcePort")?.parse().ok()?,
                udp: data("Protocol")? == "17",
            })
        };
        out.extend(parsed());
    }
    (out, newest)
}

pub fn connections(after: u64) -> (Vec<Connection>, u64) {
    let query = format!("/q:*[System[(EventID=5156 or EventID=5157) and EventRecordID>{after}]]");
    let Ok(out) = Command::new("wevtutil").args(["qe", "Security", "/f:xml", &query]).creation_flags(NO_WINDOW).output() else {
        return (Vec::new(), after);
    };
    let (found, newest) = parse_connections(&String::from_utf8_lossy(&out.stdout));
    (found, newest.max(after))
}

pub fn clipboard_set(text: &str) {
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("Set-Clipboard -Value '{}'", text.replace('\'', ""))])
        .creation_flags(NO_WINDOW)
        .output();
}

pub fn clipboard_get() -> String {
    Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", "Get-Clipboard -Raw"])
        .creation_flags(NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub fn script_logging() {
    if let Ok((key, _)) = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(r"SOFTWARE\Policies\Microsoft\Windows\PowerShell\ScriptBlockLogging") {
        let _ = key.set_value("EnableScriptBlockLogging", &1u32);
    }
}

fn set(root: HKEY, path: &str, name: &str, value: &str) {
    if let Ok((key, _)) = RegKey::predef(root).create_subkey(path) {
        let _ = key.set_value(name, &value);
    }
}

fn set_lines(path: &str, name: &str, lines: &[&str]) {
    let mut bytes: Vec<u8> = Vec::new();
    for line in lines {
        bytes.extend(line.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    }
    bytes.extend([0, 0]);
    if let Ok((key, _)) = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(path) {
        let _ = key.set_raw_value(name, &RegValue { vtype: REG_MULTI_SZ, bytes });
    }
}

pub fn disguise() {
    let bios = r"HARDWARE\DESCRIPTION\System\BIOS";
    for (name, value) in [
        ("SystemManufacturer", "Dell Inc."),
        ("SystemProductName", "OptiPlex 7090"),
        ("SystemFamily", "OptiPlex"),
        ("BIOSVendor", "Dell Inc."),
        ("BIOSVersion", "1.14.0"),
        ("BaseBoardManufacturer", "Dell Inc."),
        ("BaseBoardProduct", "0J37VM"),
    ] {
        set(HKEY_LOCAL_MACHINE, bios, name, value);
    }
    set_lines(r"HARDWARE\DESCRIPTION\System", "SystemBiosVersion", &["DELL - 1072009", "1.14.0"]);
    set_lines(r"HARDWARE\DESCRIPTION\System", "VideoBiosVersion", &["Intel Video BIOS"]);
    let computer = COMPUTER;
    std::env::set_var("COMPUTERNAME", computer);
    set(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\ComputerName\ActiveComputerName", "ComputerName", computer);
    set(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters", "Hostname", computer);

    for (id, name) in [("GoogleChrome", "Google Chrome"), ("Office16", "Microsoft Office Professional Plus 2021"), ("7-Zip", "7-Zip 24.09 (x64)"), ("VLC", "VLC media player"), ("AcroReader", "Adobe Acrobat (64-bit)"), ("Spotify", "Spotify"), ("Discord", "Discord"), ("Steam", "Steam")] {
        let path = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{id}");
        set(HKEY_LOCAL_MACHINE, &path, "DisplayName", name);
    }

    if let Ok((key, _)) = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") {
        let year_ago = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs().saturating_sub(380 * 86_400) as u32;
        let _ = key.set_value("InstallDate", &year_ago);
    }
    disk_enum_disguised();

    let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) else { return };
    for (folder, names) in [
        ("Documents", &["Butce-2026.xlsx", "Invoice_0412.pdf", "meeting-notes.txt", "passwords-old.txt", "CV.docx", "project-plan.docx"][..]),
        ("Desktop", &["todo.txt", "Q4 report.pdf", "vpn-info.txt"][..]),
        ("Pictures", &["IMG_2041.jpg", "IMG_2042.jpg", "scan0003.png"][..]),
        ("Downloads", &["setup-drivers.zip", "ticket.pdf"][..]),
    ] {
        let dir = profile.join(folder);
        let _ = std::fs::create_dir_all(&dir);
        for (i, name) in names.iter().enumerate() {
            let _ = std::fs::write(dir.join(name), format!("{name}\n").repeat(200 + i * 37));
        }
    }
}

pub fn looks_virtual(value: &str) -> bool {
    let v = value.to_lowercase().replace(['_', '&'], " ");
    ["vmware", "vbox", "virtualbox", "qemu", "virtual hd", "virtual disk", "red hat virtio", "xen"].iter().any(|s| v.contains(s))
}

fn disk_enum_disguised() {
    let path = r"SYSTEM\CurrentControlSet\Services\Disk\Enum";
    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(path) else { return };
    let names: Vec<String> = key.enum_values().filter_map(|v| Some(v.ok()?.0)).collect();
    for name in names {
        if matches!(key.get_value::<String, _>(&name), Ok(value) if looks_virtual(&value)) {
            set(HKEY_LOCAL_MACHINE, path, &name, r"SCSI\Disk&Ven_ST2000DM&Prod_001-1CH164&Rev_CC27\4&word&0");
        }
    }
}

type Entries = BTreeSet<(String, String)>;

fn values(root: HKEY, label: &str, path: &str, out: &mut Entries) {
    let Ok(key) = RegKey::predef(root).open_subkey(path) else { return };
    for (name, value) in key.enum_values().flatten() {
        out.insert((format!("{label}\\{path}"), format!("{name} = {value}")));
    }
}

fn subkey_value(label: &str, path: &str, name: &str, out: &mut Entries) {
    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(path) else { return };
    for sub in key.enum_keys().flatten() {
        if name == "ImagePath" && sub.contains('_') {
            continue;
        }
        if let Ok(value) = key.open_subkey(&sub).and_then(|k| k.get_value::<String, _>(name)) {
            out.insert((format!("{label}\\{path}"), format!("{sub} = {value}")));
        }
    }
}

fn files(dir: &Path, depth: u8, out: &mut Entries) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() && depth > 0 {
            files(&path, depth - 1, out);
        } else if !path.is_dir() && entry.file_name() != "desktop.ini" {
            out.insert((dir.display().to_string(), entry.file_name().to_string_lossy().into_owned()));
        }
    }
}

pub fn autostarts() -> Entries {
    let mut out = Entries::new();
    for (root, label) in [(HKEY_LOCAL_MACHINE, "HKLM"), (HKEY_CURRENT_USER, "HKCU")] {
        for path in [
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce",
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer\Run",
        ] {
            values(root, label, path, &mut out);
        }
    }
    let winlogon = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon";
    if let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(winlogon) {
        for name in ["Shell", "Userinit"] {
            if let Ok(value) = key.get_value::<String, _>(name) {
                out.insert((format!("HKLM\\{winlogon}"), format!("{name} = {value}")));
            }
        }
    }
    values(HKEY_LOCAL_MACHINE, "HKLM", r"SOFTWARE\Microsoft\Windows Defender\Exclusions\Paths", &mut out);
    values(HKEY_LOCAL_MACHINE, "HKLM", r"SOFTWARE\Microsoft\Windows Defender\Exclusions\Processes", &mut out);
    subkey_value("HKLM", r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options", "Debugger", &mut out);
    subkey_value("HKLM", r"SYSTEM\CurrentControlSet\Services", "ImagePath", &mut out);
    for var in ["APPDATA", "ProgramData"] {
        if let Some(base) = std::env::var_os(var) {
            files(&Path::new(&base).join(r"Microsoft\Windows\Start Menu\Programs\Startup"), 0, &mut out);
        }
    }
    if let Some(windows) = std::env::var_os("SystemRoot") {
        files(&Path::new(&windows).join(r"System32\Tasks"), 4, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_virtual_disk_identifiers() {
        assert!(looks_virtual(r"SCSI\Disk&Ven_VMware_&Prod_Virtual_disk\5&1a2b3c&0&000000"));
        assert!(looks_virtual(r"SCSI\Disk&Ven_Msft&Prod_Virtual_Disk\2&1a2b3c&0&000000"));
        assert!(!looks_virtual(r"SCSI\Disk&Ven_ST2000DM&Prod_001-1CH164\4&word&0"));
    }

    #[test]
    fn reads_outgoing_connections_from_the_security_log() {
        let event = |record, direction, port| format!(
            "<Event xmlns='x'><System><EventRecordID>{record}</EventRecordID></System><EventData><Data Name='ProcessId'>42</Data><Data Name='Direction'>{direction}</Data><Data Name='SourceAddress'>10.77.0.2</Data><Data Name='SourcePort'>50000</Data><Data Name='DestAddress'>198.51.100.9</Data><Data Name='DestPort'>{port}</Data><Data Name='Protocol'>6</Data></EventData></Event>"
        );
        let (found, newest) = parse_connections(&(event(7, "%%14593", 8081) + &event(9, "%%14592", 80)));
        assert_eq!(newest, 9);
        assert_eq!(found, [Connection { pid: 42, ip: "198.51.100.9".into(), port: 8081, local: 50000, udp: false }]);
    }
}
