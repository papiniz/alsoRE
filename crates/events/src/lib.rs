use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
#[serde(rename_all = "lowercase")]
pub enum FileOp {
    Create,
    Write,
    Delete,
    Rename,
    Read,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Event {
    Sample { ms: u64, pid: u32 },
    Process { ms: u64, pid: u32, ppid: u32, image: String, cmd: String },
    Exit { ms: u64, pid: u32 },
    Running { ms: u64, pid: u32 },
    Inject { ms: u64, pid: u32, target: u32 },
    Image { ms: u64, pid: u32, path: String },
    File { ms: u64, pid: u32, op: FileOp, path: String },
    Drop { ms: u64, path: String, size: u64, sha256: String, program: bool, saved: bool },
    Reg { ms: u64, pid: u32, delete: bool, key: String, value: String, data: String },
    Dns { ms: u64, pid: u32, name: String },
    Connect { ms: u64, pid: u32, ip: String, port: u16, udp: bool, local: u16 },
    Http { ms: u64, pid: u32, from: u16, tls: bool, method: String, url: String, headers: String, body: String, size: u64 },
    Raw { ms: u64, pid: u32, from: u16, ip: String, port: u16, data: String, size: u64 },
    Script { ms: u64, pid: u32, text: String },
    Wmi { ms: u64, pid: u32, query: String },
    Persist { ms: u64, place: String, entry: String },
    Tls { ms: u64, from: u16, ja3: String, sni: Option<String>, completed: bool },
    Hit { ms: u64, from: u16, label: String, how: String },
    Clipboard { ms: u64, before: String, after: String },
    Kernel { ms: u64, pid: u32, ppid: u32, image: String },
    Driver { ms: u64, path: String },
    Note { ms: u64, text: String },
}

impl Event {
    pub fn pid(&self) -> Option<u32> {
        use Event::*;
        match self {
            Sample { pid, .. } | Process { pid, .. } | Exit { pid, .. } | Running { pid, .. } | Inject { pid, .. } | Image { pid, .. } | File { pid, .. } => Some(*pid),
            Reg { pid, .. } | Dns { pid, .. } | Connect { pid, .. } | Script { pid, .. } | Wmi { pid, .. } => Some(*pid),
            Http { pid, .. } | Raw { pid, .. } => (*pid != 0).then_some(*pid),
            Drop { .. } | Persist { .. } | Tls { .. } | Hit { .. } | Clipboard { .. } | Kernel { .. } | Driver { .. } | Note { .. } => None,
        }
    }
}

pub fn is_noise_path(path: &str) -> bool {
    let p = path.to_lowercase();
    [
        "__psscriptpolicytest_",
        "\\powershell\\moduleanalysiscache",
        "\\powershell\\startupprofiledata",
        "\\device\\vmsmb",
        "\\windows\\system32\\winevt\\",
        "\\windows\\prefetch\\",
        "\\inetcache\\",
        "\\cryptneturlcache\\",
    ]
    .iter()
    .any(|s| p.contains(s))
        || p.ends_with(".mui")
}

#[derive(Default)]
pub struct Tree {
    members: HashSet<u32>,
    written: HashSet<String>,
}

impl Tree {
    pub fn observe(&mut self, event: &Event) -> bool {
        match event {
            Event::Sample { pid, .. } => self.members.insert(*pid),
            Event::Process { pid, ppid, image, .. } => {
                (self.members.contains(ppid) || self.written.contains(&image.to_lowercase())) && self.members.insert(*pid)
            }
            Event::Inject { pid, target, .. } => self.members.contains(pid) && self.members.insert(*target),
            Event::File { pid, op: FileOp::Create | FileOp::Write | FileOp::Rename, path, .. } => {
                self.members.contains(pid) && self.written.insert(path.to_lowercase())
            }
            _ => false,
        }
    }

    pub fn forget(&mut self, pid: u32) {
        self.members.remove(&pid);
    }

    pub fn would_join(&self, ppid: u32, image: &str) -> bool {
        self.members.contains(&ppid) || self.written.contains(&image.to_lowercase())
    }

    pub fn has(&self, pid: u32) -> bool {
        self.members.contains(&pid)
    }

    pub fn of(events: &[Event]) -> Self {
        let mut tree = Self::default();
        loop {
            let mut grew = false;
            for event in events {
                grew |= tree.observe(event);
            }
            if !grew {
                break;
            }
        }
        tree
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub sample: String,
    pub seconds: u64,
    pub fake_network: bool,
    pub hide_vm: bool,
    pub kernel: bool,
    pub profile: String,
    pub addresses: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self { sample: String::new(), seconds: 120, fake_network: true, hide_vm: true, kernel: false, profile: "all".into(), addresses: Vec::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Status {
    pub phase: String,
    pub elapsed: u64,
    pub total: u64,
}
