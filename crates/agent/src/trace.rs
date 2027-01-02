use anyhow::{anyhow, Result};
use ferrisetw::parser::{Parser, Pointer};
use ferrisetw::provider::{kernel_providers, Provider};
use ferrisetw::trace::{KernelTrace, UserTrace};
use ferrisetw::{EventRecord, SchemaLocator, GUID};
use re_events::{Event, FileOp};
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone)]
pub struct Sink {
    sender: Sender<Event>,
    started: Instant,
}

impl Sink {
    pub fn new(sender: Sender<Event>) -> Self {
        Self { sender, started: Instant::now() }
    }

    pub fn ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    pub fn send(&self, event: Event) {
        let _ = self.sender.send(event);
    }

    pub fn note(&self, text: impl Into<String>) {
        self.send(Event::Note { ms: self.ms(), text: text.into() });
    }
}

pub struct Volumes(Vec<(String, String)>);

impl Volumes {
    pub fn read() -> Self {
        let mut out = Vec::new();
        for letter in b'A'..=b'Z' {
            let name: Vec<u16> = format!("{}:", letter as char).encode_utf16().chain([0]).collect();
            let mut target = [0u16; 512];
            let n = unsafe { windows_sys::Win32::Storage::FileSystem::QueryDosDeviceW(name.as_ptr(), target.as_mut_ptr(), 512) };
            if n > 0 {
                let device = String::from_utf16_lossy(&target[..target.iter().position(|&c| c == 0).unwrap_or(0)]);
                out.push((device, format!("{}:", letter as char)));
            }
        }
        Self(out)
    }

    pub fn dos(&self, path: &str) -> String {
        for (device, letter) in &self.0 {
            if let Some(rest) = path.strip_prefix(device.as_str()).filter(|r| r.starts_with('\\')) {
                return format!("{letter}{rest}");
            }
        }
        path.to_string()
    }
}

fn parsed(record: &EventRecord, locator: &SchemaLocator, with: impl FnOnce(&Parser)) {
    if let Ok(schema) = locator.event_schema(record) {
        with(&Parser::create(record, &schema));
    }
}

fn text(parser: &Parser, name: &str) -> String {
    parser.try_parse::<String>(name).unwrap_or_default().trim_end_matches('\0').to_string()
}

fn number(parser: &Parser, name: &str) -> u32 {
    parser.try_parse::<u32>(name).unwrap_or(0)
}

fn pointer(parser: &Parser, name: &str) -> usize {
    parser.try_parse::<Pointer>(name).map(|p| *p).unwrap_or(0)
}

fn kernel(sink: Sink, volumes: Arc<Volumes>) -> Result<KernelTrace> {
    let s = sink.clone();
    let process = Provider::kernel(&kernel_providers::PROCESS_PROVIDER)
        .add_callback(move |record: &EventRecord, locator: &SchemaLocator| {
            let opcode = record.opcode();
            if !matches!(opcode, 1..=3) {
                return;
            }
            parsed(record, locator, |p| {
                let pid = number(p, "ProcessId");
                let ms = s.ms();
                if opcode == 3 {
                    s.send(Event::Running { ms, pid });
                } else if opcode == 1 {
                    s.send(Event::Process { ms, pid, ppid: number(p, "ParentId"), image: text(p, "ImageFileName"), cmd: text(p, "CommandLine") });
                } else {
                    s.send(Event::Exit { ms, pid });
                }
            });
        })
        .build();

    let s = sink.clone();
    let thread = Provider::kernel(&kernel_providers::THREAD_PROVIDER)
        .add_callback(move |record: &EventRecord, locator: &SchemaLocator| {
            if record.opcode() != 1 {
                return;
            }
            parsed(record, locator, |p| {
                let (creator, target) = (record.process_id(), number(p, "ProcessId"));
                if creator != target && creator > 4 && creator != u32::MAX && target > 4 {
                    s.send(Event::Inject { ms: s.ms(), pid: creator, target });
                }
            });
        })
        .build();

    let s = sink.clone();
    let image = Provider::kernel(&kernel_providers::IMAGE_LOAD_PROVIDER)
        .add_callback(move |record: &EventRecord, locator: &SchemaLocator| {
            if record.opcode() != 10 {
                return;
            }
            parsed(record, locator, |p| {
                let path = volumes.dos(&text(p, "FileName"));
                let lower = path.to_lowercase();
                if !lower.contains("\\windows\\") {
                    s.send(Event::Image { ms: s.ms(), pid: number(p, "ProcessId"), path });
                }
            });
        })
        .build();

    KernelTrace::new()
        .named("PerfDiagKernel".into())
        .enable(process)
        .enable(thread)
        .enable(image)
        .start_and_process()
        .map_err(|e| anyhow!("kernel trace: {e:?}"))
}

#[derive(Default)]
struct Names {
    files: HashMap<usize, String>,
    keys: HashMap<usize, String>,
}

impl Names {
    fn trim(&mut self) {
        if self.files.len() > 100_000 {
            self.files.clear();
        }
        if self.keys.len() > 100_000 {
            self.keys.clear();
        }
    }
}

pub fn registry_data(kind: u32, data: &[u8]) -> String {
    let wide = || {
        let units: Vec<u16> = data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        String::from_utf16_lossy(&units).trim_end_matches('\0').replace('\0', " | ")
    };
    match kind {
        1 | 2 | 7 => wide(),
        4 if data.len() >= 4 => u32::from_le_bytes([data[0], data[1], data[2], data[3]]).to_string(),
        11 if data.len() >= 8 => u64::from_le_bytes(data[..8].try_into().unwrap_or_default()).to_string(),
        _ => data.iter().take(48).map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "),
    }
}

fn join(base: &str, relative: &str) -> String {
    match (base.is_empty(), relative.is_empty()) {
        (true, _) => relative.to_string(),
        (_, true) => base.to_string(),
        _ => format!("{}\\{}", base.trim_end_matches('\\'), relative),
    }
}

fn manifest(guid: u128, keywords: u64, callback: impl FnMut(&EventRecord, &SchemaLocator) + Send + Sync + 'static) -> Provider {
    let builder = Provider::by_guid(GUID::from_u128(guid)).add_callback(callback);
    if keywords == 0 { builder } else { builder.any(keywords) }.build()
}

fn user(sink: Sink, volumes: Arc<Volumes>) -> Result<UserTrace> {
    let names = Arc::new(Mutex::new(Names::default()));

    let (s, n, v) = (sink.clone(), names.clone(), volumes);
    let files = manifest(0xedd08927_9cc4_4e65_b970_c2560fb5c289, 0x10 | 0x80 | 0x200 | 0x400 | 0x800 | 0x1000, move |record, locator| {
        let id = record.event_id();
        if !matches!(id, 12 | 16 | 26 | 27 | 30) {
            return;
        }
        let pid = record.process_id();
        parsed(record, locator, |p| {
            let mut names = n.lock().unwrap_or_else(|e| e.into_inner());
            names.trim();
            let (op, path) = match id {
                12 => {
                    let path = v.dos(&text(p, "FileName"));
                    names.files.insert(pointer(p, "FileObject"), path.clone());
                    if !holds_secrets(&path) {
                        return;
                    }
                    (FileOp::Read, path)
                }
                30 => {
                    let path = v.dos(&text(p, "FileName"));
                    names.files.insert(pointer(p, "FileObject"), path.clone());
                    (FileOp::Create, path)
                }
                16 => match names.files.get(&pointer(p, "FileObject")) {
                    Some(path) => (FileOp::Write, path.clone()),
                    None => return,
                },
                26 => (FileOp::Delete, v.dos(&text(p, "FilePath"))),
                _ => (FileOp::Rename, v.dos(&text(p, "FilePath"))),
            };
            drop(names);
            s.send(Event::File { ms: s.ms(), pid, op, path });
        });
    });

    let (s, n) = (sink.clone(), names);
    let registry = manifest(0x70eb4f03_c1de_4f73_a051_33d13d5413bd, 0, move |record, locator| {
        let id = record.event_id();
        if !matches!(id, 1 | 2 | 3 | 5 | 6) {
            return;
        }
        let pid = record.process_id();
        parsed(record, locator, |p| {
            let mut names = n.lock().unwrap_or_else(|e| e.into_inner());
            names.trim();
            let object = pointer(p, "KeyObject");
            if id == 1 || id == 2 {
                let base = match text(p, "BaseName") {
                    b if b.is_empty() => names.keys.get(&pointer(p, "BaseObject")).cloned().unwrap_or_default(),
                    b => b,
                };
                let key = join(&base, &text(p, "RelativeName"));
                if looks_for_vm(&key) {
                    s.send(Event::Reg { ms: s.ms(), pid, delete: false, key: key.clone(), value: String::new(), data: "(opened)".into() });
                }
                names.keys.insert(object, key);
                return;
            }
            let key = match text(p, "KeyName") {
                k if k.is_empty() => names.keys.get(&object).cloned().unwrap_or_default(),
                k => k,
            };
            drop(names);
            let value = text(p, "ValueName");
            let data = if id == 5 {
                registry_data(number(p, "Type"), &p.try_parse::<Vec<u8>>("CapturedData").unwrap_or_default())
            } else {
                String::new()
            };
            s.send(Event::Reg { ms: s.ms(), pid, delete: id != 5, key, value, data });
        });
    });

    let s = sink.clone();
    let dns = manifest(0x1c95126e_7eea_49a9_a3fe_a378b03ddb4d, 0, move |record, locator| {
        if record.event_id() != 3006 {
            return;
        }
        parsed(record, locator, |p| s.send(Event::Dns { ms: s.ms(), pid: record.process_id(), name: text(p, "QueryName") }));
    });

    let s = sink.clone();
    let powershell = manifest(0xa0c1853b_5c40_4b15_8766_3cf1c58f985a, 0, move |record, locator| {
        if record.event_id() != 4104 {
            return;
        }
        parsed(record, locator, |p| {
            let text = text(p, "ScriptBlockText").chars().take(8000).collect();
            s.send(Event::Script { ms: s.ms(), pid: record.process_id(), text });
        });
    });

    let s = sink;
    let wmi = manifest(0x1418ef04_b0b4_4623_bf7e_d74ab47bbdaa, 0, move |record, locator| {
        if record.event_id() != 11 {
            return;
        }
        parsed(record, locator, |p| s.send(Event::Wmi { ms: s.ms(), pid: number(p, "ClientProcessId"), query: text(p, "Operation") }));
    });

    UserTrace::new()
        .named("PerfDiagUser".into())
        .enable(files)
        .enable(registry)
        .enable(dns)
        .enable(powershell)
        .enable(wmi)
        .start_and_process()
        .map_err(|e| anyhow!("event trace: {e:?}"))
}

pub fn holds_secrets(path: &str) -> bool {
    let p = path.to_lowercase();
    [
        "\\login data", "\\cookies", "\\web data", "logins.json", "key4.db", "\\local state", "wallet.dat", "\\.ssh\\id_", "\\wallets\\", "\\.aws\\credentials", "\\.git-credentials",
        "\\.npmrc", "\\.docker\\config.json", "\\.env", "\\exodus\\", "\\electrum\\", "\\discord\\local storage", "\\telegram desktop\\tdata", "\\filezilla\\",
        "loginusers.vdf", "\\vpn\\credentials", "\\accounts.txt", "wallet backup", "\\local extension settings\\",
    ]
        .iter()
        .any(|s| p.contains(s))
}

pub fn looks_for_vm(key: &str) -> bool {
    let k = key.to_lowercase();
    ["vbox", "virtualbox", "vmware", "vmtools", "qemu", "\\virtual machine\\guest", "sandboxie", "hardware\\description\\system\\bios", "services\\disk\\enum", "vmicheartbeat", "\\services\\xen"]
        .iter()
        .any(|s| k.contains(s))
}

pub struct Traces {
    kernel: Option<KernelTrace>,
    user: Option<UserTrace>,
}

impl Traces {
    pub fn start(sink: &Sink) -> Self {
        let volumes = Arc::new(Volumes::read());
        let kernel = kernel(sink.clone(), volumes.clone()).map_err(|e| sink.note(e.to_string())).ok();
        let user = user(sink.clone(), volumes).map_err(|e| sink.note(e.to_string())).ok();
        Self { kernel, user }
    }

    pub fn working(&self) -> bool {
        self.kernel.is_some() && self.user.is_some()
    }

    pub fn stop(self) {
        if let Some(trace) = self.kernel {
            let _ = trace.stop();
        }
        if let Some(trace) = self.user {
            let _ = trace.stop();
        }
    }
}
