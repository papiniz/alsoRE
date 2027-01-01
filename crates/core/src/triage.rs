use anyhow::{bail, Context, Result};
use goblin::Object;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const MAX_SIZE: u64 = 300 * 1024 * 1024;
const MAX_STRINGS: usize = 300_000;

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub name: String,
    pub virtual_size: u64,
    pub raw_size: u64,
    pub entropy: f64,
    pub flags: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Library {
    pub name: String,
    pub functions: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Text {
    pub offset: u64,
    pub value: String,
    pub kind: &'static str,
    pub wide: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Packer {
    pub names: Vec<String>,
    pub source: &'static str,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub md5: String,
    pub sha1: String,
    pub sha256: String,
    pub format: String,
    pub arch: String,
    pub entry: Option<u64>,
    pub timestamp: Option<i64>,
    pub entropy: f64,
    pub dotnet: bool,
    pub protections: Vec<(String, bool)>,
    pub sections: Vec<Section>,
    pub imports: Vec<Library>,
    pub exports: Vec<String>,
    pub capabilities: BTreeMap<&'static str, Vec<String>>,
    pub strings: Vec<Text>,
    pub string_count: usize,
    pub packer: Packer,
}

pub fn entropy(data: &[u8]) -> f64 {
    if data.is_empty() {
        return 0.0;
    }
    let mut counts = [0u64; 256];
    for &b in data {
        counts[b as usize] += 1;
    }
    let total = data.len() as f64;
    counts
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f64 / total;
            -p * p.log2()
        })
        .sum()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

const CAPABILITIES: &[(&str, &[&str])] = &[
    ("injection", &["WriteProcessMemory", "CreateRemoteThread", "VirtualAllocEx", "NtMapViewOfSection", "QueueUserAPC", "SetThreadContext", "ptrace"]),
    ("antidebug", &["IsDebuggerPresent", "CheckRemoteDebuggerPresent", "NtQueryInformationProcess", "OutputDebugString"]),
    ("network", &["WSAStartup", "socket", "connect", "InternetOpen", "InternetConnect", "HttpSendRequest", "WinHttpOpen", "URLDownloadToFile", "getaddrinfo"]),
    ("crypto", &["CryptEncrypt", "CryptDecrypt", "CryptAcquireContext", "BCryptEncrypt", "BCryptDecrypt", "CryptGenRandom"]),
    ("persistence", &["RegSetValue", "CreateService", "ChangeServiceConfig", "SetWindowsHookEx"]),
    ("process", &["CreateProcess", "ShellExecute", "WinExec", "OpenProcess", "TerminateProcess", "execve", "system"]),
    ("files", &["CreateFile", "WriteFile", "DeleteFile", "FindFirstFile", "MoveFile"]),
    ("keyboard", &["GetAsyncKeyState", "GetKeyState", "RegisterRawInputDevices", "GetClipboardData"]),
    ("privilege", &["AdjustTokenPrivileges", "LookupPrivilegeValue", "ImpersonateLoggedOnUser", "DuplicateTokenEx"]),
    ("loading", &["LoadLibrary", "GetProcAddress", "dlopen", "dlsym"]),
];

fn matches_api(import: &str, api: &str) -> bool {
    import
        .strip_prefix(api)
        .is_some_and(|rest| matches!(rest, "" | "A" | "W" | "Ex" | "ExA" | "ExW"))
}

pub fn capabilities(imports: &[Library]) -> BTreeMap<&'static str, Vec<String>> {
    let mut out: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for name in imports.iter().flat_map(|l| &l.functions) {
        for (code, apis) in CAPABILITIES {
            if apis.iter().any(|a| matches_api(name, a)) {
                let list = out.entry(code).or_default();
                if !list.contains(name) {
                    list.push(name.clone());
                }
            }
        }
    }
    out
}

fn classify(value: &str) -> &'static str {
    let lower = value.to_ascii_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    if has(&["http://", "https://", "ftp://", "ws://", "wss://"]) {
        "url"
    } else if is_ipv4(value) {
        "ip"
    } else if has(&["hkey_", "software\\", "system\\currentcontrolset"]) {
        "registry"
    } else if has(&["cmd.exe", "powershell", "/bin/sh", "schtasks", "rundll32", "vssadmin", "wmic "]) {
        "command"
    } else if has(&["-----begin", "aes-", "sha256", "rsa ", "chacha", "ransom", "bitcoin", "wallet"]) {
        "crypto"
    } else if value.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !value.contains(' ')) {
        "email"
    } else if value.get(1..3) == Some(":\\") || value.starts_with("\\\\") || has(&["%appdata%", "%temp%", "/etc/", "/usr/"]) {
        "path"
    } else {
        "plain"
    }
}

fn is_ipv4(value: &str) -> bool {
    let host = value.split([':', '/']).next().unwrap_or("");
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u8>().is_ok()) && host != "0.0.0.0"
}

pub fn strings(data: &[u8]) -> Vec<Text> {
    let printable = |b: u8| (0x20..0x7f).contains(&b) || b == b'\t';
    let mut out = Vec::new();
    let mut push = |offset: usize, bytes: Vec<u8>, wide: bool| {
        if bytes.len() >= 5 && out.len() < MAX_STRINGS {
            let value: String = String::from_utf8_lossy(&bytes).chars().take(400).collect();
            out.push(Text { offset: offset as u64, kind: classify(&value), value, wide });
        }
    };
    let mut start = 0;
    for i in 0..=data.len() {
        if i == data.len() || !printable(data[i]) {
            push(start, data[start..i].to_vec(), false);
            start = i + 1;
        }
    }
    for parity in 0..2 {
        let mut run = Vec::new();
        let mut at = parity;
        let mut i = parity;
        while i + 1 < data.len() {
            if printable(data[i]) && data[i + 1] == 0 {
                if run.is_empty() {
                    at = i;
                }
                run.push(data[i]);
            } else {
                push(at, std::mem::take(&mut run), true);
            }
            i += 2;
        }
        push(at, run, true);
    }
    out
}

fn select(mut all: Vec<Text>) -> Vec<Text> {
    let mut seen = BTreeSet::new();
    all.retain(|t| seen.insert(t.value.clone()));
    let (mut hits, mut rest): (Vec<Text>, Vec<Text>) = all.into_iter().partition(|t| t.kind != "plain");
    hits.sort_by_key(|t| (t.kind, t.offset));
    hits.truncate(600);
    rest.truncate(1400);
    hits.extend(rest);
    hits
}

const PACKER_SECTIONS: &[(&str, &str)] = &[
    ("upx", "UPX"), (".aspack", "ASPack"), (".adata", "ASPack"), (".mpress", "MPRESS"), (".vmp", "VMProtect"),
    (".themida", "Themida"), (".winlice", "WinLicense"), (".petite", "Petite"), (".enigma", "Enigma"), (".nsp", "NsPack"),
];

fn heuristic_packer(report: &Report) -> Vec<String> {
    let mut names = BTreeSet::new();
    for section in &report.sections {
        let lower = section.name.to_ascii_lowercase();
        for (prefix, packer) in PACKER_SECTIONS {
            if lower.starts_with(prefix) {
                names.insert(packer.to_string());
            }
        }
    }
    let dense_code = report.sections.iter().any(|s| s.flags.contains('x') && s.entropy > 7.2 && s.raw_size > 4096);
    let few_imports = report.imports.iter().map(|l| l.functions.len()).sum::<usize>() < 8;
    if names.is_empty() && dense_code {
        names.insert(if few_imports { "high entropy code, very few imports" } else { "high entropy code" }.to_string());
    }
    names.into_iter().collect()
}

pub fn die_packers(json: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for detect in json["detects"].as_array().into_iter().flatten() {
        for value in detect["values"].as_array().into_iter().flatten() {
            let kind = value["type"].as_str().unwrap_or("").to_ascii_lowercase();
            if ["packer", "protector", "cryptor", "obfuscator", ".net obfuscator"].iter().any(|k| kind.contains(k)) {
                let name = value["name"].as_str().unwrap_or("").to_string();
                let version = value["version"].as_str().unwrap_or("");
                out.push(format!("{name} {version}").trim().to_string());
            }
        }
    }
    out
}

fn section(name: String, data: &[u8], offset: u64, raw: u64, virtual_size: u64, flags: String) -> Section {
    let start = (offset as usize).min(data.len());
    let end = start.saturating_add(raw as usize).min(data.len());
    Section { name, virtual_size, raw_size: raw, entropy: entropy(&data[start..end]), flags }
}

fn parse_pe(data: &[u8], pe: &goblin::pe::PE, report: &mut Report) {
    report.format = match (pe.is_64, pe.is_lib) {
        (true, true) => "PE32+ DLL",
        (true, false) => "PE32+",
        (false, true) => "PE32 DLL",
        (false, false) => "PE32",
    }
    .into();
    report.arch = match pe.header.coff_header.machine {
        0x14c => "x86".into(),
        0x8664 => "x86-64".into(),
        0xaa64 => "ARM64".into(),
        0x1c0 | 0x1c4 => "ARM".into(),
        other => format!("machine 0x{other:x}"),
    };
    report.entry = Some(u64::from(pe.entry));
    report.timestamp = Some(i64::from(pe.header.coff_header.time_date_stamp)).filter(|t| *t > 0);
    report.dotnet = pe.clr_data.is_some();
    if let Some(optional) = pe.header.optional_header {
        let flags = optional.windows_fields.dll_characteristics;
        for (name, bit) in [("ASLR", 0x40u16), ("High entropy ASLR", 0x20), ("DEP", 0x100), ("CFG", 0x4000)] {
            report.protections.push((name.into(), flags & bit != 0));
        }
    }
    report.protections.push(("Signature present".into(), !pe.certificates.is_empty()));
    for s in &pe.sections {
        let mut flags = String::new();
        for (ch, bit) in [('r', 0x4000_0000u32), ('w', 0x8000_0000), ('x', 0x2000_0000)] {
            if s.characteristics & bit != 0 {
                flags.push(ch);
            }
        }
        let name = s.name().map(String::from).unwrap_or_else(|_| "?".into());
        report.sections.push(section(
            name, data, u64::from(s.pointer_to_raw_data), u64::from(s.size_of_raw_data), u64::from(s.virtual_size), flags,
        ));
    }
    let mut libraries: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for import in &pe.imports {
        libraries.entry(import.dll.to_string()).or_default().push(import.name.to_string());
    }
    report.imports = libraries.into_iter().map(|(name, functions)| Library { name, functions }).collect();
    report.exports = pe.exports.iter().filter_map(|e| e.name.map(String::from)).take(2000).collect();
}

fn parse_elf(data: &[u8], elf: &goblin::elf::Elf, report: &mut Report) {
    use goblin::elf::{header, program_header as ph, section_header as sh};
    report.format = format!(
        "ELF{} {}",
        if elf.is_64 { 64 } else { 32 },
        match elf.header.e_type {
            header::ET_EXEC => "executable",
            header::ET_DYN => "shared object",
            header::ET_REL => "object",
            header::ET_CORE => "core",
            _ => "file",
        }
    );
    report.arch = header::machine_to_str(elf.header.e_machine).to_string();
    report.entry = Some(elf.entry);
    let stack = elf.program_headers.iter().find(|p| p.p_type == ph::PT_GNU_STACK);
    let has_symbol = |name: &str| elf.dynsyms.iter().any(|s| elf.dynstrtab.get_at(s.st_name) == Some(name));
    report.protections = vec![
        ("PIE".into(), elf.header.e_type == header::ET_DYN),
        ("NX".into(), stack.is_some_and(|p| p.p_flags & ph::PF_X == 0)),
        ("RELRO".into(), elf.program_headers.iter().any(|p| p.p_type == ph::PT_GNU_RELRO)),
        ("Stack canary".into(), has_symbol("__stack_chk_fail")),
        ("Symbols".into(), !elf.syms.is_empty()),
    ];
    for s in &elf.section_headers {
        if s.sh_type == sh::SHT_NULL {
            continue;
        }
        let mut flags = String::from("r");
        if s.sh_flags & u64::from(sh::SHF_WRITE) != 0 {
            flags.push('w');
        }
        if s.sh_flags & u64::from(sh::SHF_EXECINSTR) != 0 {
            flags.push('x');
        }
        let name = elf.shdr_strtab.get_at(s.sh_name).unwrap_or("?").to_string();
        let raw = if s.sh_type == sh::SHT_NOBITS { 0 } else { s.sh_size };
        report.sections.push(section(name, data, s.sh_offset, raw, s.sh_size, flags));
    }
    let mut imported = Vec::new();
    let mut exported = Vec::new();
    for symbol in elf.dynsyms.iter() {
        let Some(name) = elf.dynstrtab.get_at(symbol.st_name).filter(|n| !n.is_empty()) else { continue };
        if symbol.st_shndx == 0 {
            imported.push(name.to_string());
        } else if symbol.st_bind() == goblin::elf::sym::STB_GLOBAL {
            exported.push(name.to_string());
        }
    }
    let needed = elf.libraries.join(", ");
    if !imported.is_empty() {
        report.imports = vec![Library { name: needed, functions: imported }];
    }
    exported.truncate(2000);
    report.exports = exported;
}

pub fn analyze(path: &Path) -> Result<Report> {
    let meta = std::fs::metadata(path).with_context(|| format!("cannot open {}", path.display()))?;
    if !meta.is_file() {
        bail!("choose a file, not a folder");
    }
    if meta.len() > MAX_SIZE {
        bail!("the file is larger than 300 MB");
    }
    let data = std::fs::read(path)?;
    let mut report = Report {
        path: path.to_string_lossy().into_owned(),
        name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        size: data.len() as u64,
        md5: hex(&md5::Md5::digest(&data)),
        sha1: hex(&sha1::Sha1::digest(&data)),
        sha256: hex(&Sha256::digest(&data)),
        entropy: entropy(&data),
        ..Report::default()
    };
    match Object::parse(&data) {
        Ok(Object::PE(pe)) => parse_pe(&data, &pe, &mut report),
        Ok(Object::Elf(elf)) => parse_elf(&data, &elf, &mut report),
        Ok(Object::Mach(_)) => report.format = "Mach-O".into(),
        Ok(Object::Archive(_)) => report.format = "static library".into(),
        _ => {
            report.format = match data.get(..4) {
                Some(b"PK\x03\x04") => "ZIP archive (APK, JAR, DOCX...)",
                Some(b"%PDF") => "PDF",
                Some(b"dex\n") => "Android DEX",
                Some(b"\0asm") => "WebAssembly",
                Some([b'M', b'Z', ..]) => "DOS or damaged PE",
                Some([0xd0, 0xcf, 0x11, 0xe0]) => "OLE document (MSI, DOC...)",
                _ => "unknown",
            }
            .into()
        }
    }
    let found = strings(&data);
    report.string_count = found.len();
    report.strings = select(found);
    report.capabilities = capabilities(&report.imports);
    report.packer = Packer { names: heuristic_packer(&report), source: "heuristic" };
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_a_real_executable() {
        let report = analyze(&std::env::current_exe().unwrap()).unwrap();
        assert!(report.format.starts_with("PE32"), "{}", report.format);
        assert_eq!(report.arch, "x86-64");
        assert!(report.sections.iter().any(|s| s.name == ".text" && s.flags.contains('x') && s.entropy > 4.0));
        assert!(!report.imports.is_empty() && report.sha256.len() == 64);
    }

    #[test]
    fn extracts_and_classifies_strings() {
        let mut data = b"\x00http://example.org/a\x00\x01ten.example@mail.com\x00192.168.1.10\x00C:\\Temp\\x.dll\x00\x00\x00".to_vec();
        data.extend("HKEY_LOCAL_MACHINE".encode_utf16().flat_map(u16::to_le_bytes));
        let found = strings(&data);
        let kinds: BTreeSet<&str> = found.iter().map(|t| t.kind).collect();
        for kind in ["url", "email", "ip", "path", "registry"] {
            assert!(kinds.contains(kind), "{kind} in {found:?}");
        }
        assert!(found.iter().any(|t| t.wide && t.value == "HKEY_LOCAL_MACHINE"));
        assert!(!is_ipv4("1.2.3") && !is_ipv4("999.1.1.1"));
    }

    #[test]
    fn maps_imports_to_behaviour_and_reads_die() {
        let libs = vec![Library { name: "k".into(), functions: vec!["CreateFileW".into(), "VirtualAllocEx".into(), "Createful".into()] }];
        let caps = capabilities(&libs);
        assert_eq!(caps["files"], ["CreateFileW"]);
        assert_eq!(caps["injection"], ["VirtualAllocEx"]);
        let die = serde_json::json!({"detects":[{"values":[{"type":"Compiler","name":"MSVC"},{"type":"Packer","name":"UPX","version":"4.2"}]}]});
        assert_eq!(die_packers(&die), ["UPX 4.2"]);
        assert!((entropy(&[0, 1, 2, 3]) - 2.0).abs() < 1e-9 && entropy(&[7; 64]) == 0.0);
    }
}
