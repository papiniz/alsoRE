use re_events::{is_noise_path, Event, FileOp, Tree};
use std::collections::{BTreeSet, HashMap, HashSet};

const MOST: usize = 60_000;

#[derive(Default)]
pub struct Recorder {
    pub baseline: HashSet<u32>,
    mine: HashSet<u32>,
    parents: HashMap<u32, u32>,
    seen: HashSet<String>,
    written: usize,
    held: HashMap<u32, Vec<Event>>,
    pub tree: Tree,
    pub dropped: BTreeSet<String>,
    pub sample: u32,
    sample_seen: bool,
}

impl Recorder {
    pub fn new(monitor: u32, baseline: HashSet<u32>) -> Self {
        Self { baseline, mine: HashSet::from([monitor]), ..Default::default() }
    }

    pub fn record(&mut self, event: Event) -> Vec<Event> {
        use Event::*;
        if let Running { pid, .. } = event {
            if pid != self.sample && !self.tree.has(pid) {
                self.baseline.insert(pid);
            }
            return Vec::new();
        }
        if self.sample == 0 {
            if let Process { pid, .. } = event {
                self.baseline.insert(pid);
            }
            return if matches!(event, Note { .. }) { vec![event] } else { Vec::new() };
        }
        match &event {
            Kernel { ppid, .. } => return if self.tree.has(*ppid) { vec![event] } else { Vec::new() },
            Driver { .. } => return vec![event],
            Process { pid, ppid, image, .. } => {
                self.baseline.remove(pid);
                self.parents.insert(*pid, *ppid);
                let sample = *pid == self.sample && !std::mem::replace(&mut self.sample_seen, true);
                if !sample && !self.tree.would_join(*ppid, image) {
                    self.tree.forget(*pid);
                }
                if self.mine.contains(ppid) && !sample {
                    self.mine.insert(*pid);
                    self.held.remove(pid);
                    return Vec::new();
                }
                self.mine.remove(pid);
            }
            Inject { pid, target, .. } if !self.tree.has(*pid) || self.parents.get(target) == Some(pid) => return Vec::new(),
            _ => {}
        }
        if event.pid().is_some_and(|pid| self.mine.contains(&pid)) || self.repeated(&event) {
            return Vec::new();
        }
        self.tree.observe(&event);
        let always = matches!(event, Connect { .. } | Http { .. } | Raw { .. } | Tls { .. });
        if let Some(pid) = event.pid().filter(|pid| !always && !self.tree.has(*pid)) {
            if !self.baseline.contains(&pid) && self.held.len() < 500 {
                let waiting = self.held.entry(pid).or_default();
                if waiting.len() < 300 {
                    waiting.push(event);
                }
            }
            return Vec::new();
        }
        let joined = match &event {
            Process { pid, .. } => Some(*pid),
            Inject { target, .. } => Some(*target),
            _ => None,
        };
        let mut out = vec![event];
        if let Some(waiting) = joined.filter(|pid| self.tree.has(*pid)).and_then(|pid| self.held.remove(&pid)) {
            for late in waiting {
                self.tree.observe(&late);
                out.push(late);
            }
        }
        for event in &out {
            if let File { pid, op: FileOp::Create | FileOp::Write | FileOp::Rename, path, .. } = event {
                if self.tree.has(*pid) && self.dropped.len() < 2000 && !is_noise_path(path) {
                    self.dropped.insert(path.clone());
                }
            }
        }
        self.written += out.len();
        if self.written > MOST {
            out.clear();
        }
        out
    }

    fn repeated(&mut self, event: &Event) -> bool {
        use Event::*;
        let key = match event {
            File { pid, op, path, .. } => format!("f{pid}{op:?}{path}"),
            Reg { pid, key, value, data, delete, .. } => format!("r{pid}{delete}{key}\u{1}{value}\u{1}{data}"),
            Dns { pid, name, .. } => format!("d{pid}{name}"),
            Connect { pid, ip, port, udp: true, .. } => format!("u{pid}{ip}:{port}"),
            Image { pid, path, .. } => format!("i{pid}{path}"),
            Wmi { pid, query, .. } => format!("w{pid}{query}"),
            Inject { pid, target, .. } => format!("j{pid}>{target}"),
            Hit { from, label, .. } => format!("h{from}{label}"),
            _ => return false,
        };
        self.seen.len() >= 200_000 || !self.seen.insert(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, ppid: u32) -> Event {
        Event::Process { ms: 0, pid, ppid, image: "a.exe".into(), cmd: String::new() }
    }

    #[test]
    fn leaves_out_the_monitor_the_system_and_repeats() {
        let mut r = Recorder::new(1, HashSet::from([4, 50]));
        assert!(r.record(process(60, 50)).is_empty(), "before the sample nothing is recorded");
        r.sample = 100;
        assert!(r.record(Event::Running { ms: 0, pid: 1 }).is_empty());
        assert_eq!(r.record(Event::Sample { ms: 0, pid: 100 }).len(), 1);
        assert_eq!(r.record(process(100, 50)).len(), 1);
        assert!(r.record(process(200, 1)).is_empty());
        assert!(r.record(process(201, 200)).is_empty());
        assert!(r.record(Event::Dns { ms: 0, pid: 50, name: "windows.com".into() }).is_empty());
        let write = Event::File { ms: 0, pid: 100, op: FileOp::Write, path: r"C:\x\drop.exe".into() };
        assert_eq!(r.record(write.clone()).len(), 1);
        assert!(r.record(write).is_empty());
        assert!(r.dropped.contains(r"C:\x\drop.exe"));
        let early = Event::File { ms: 0, pid: 101, op: FileOp::Create, path: r"C:\x\late.dll".into() };
        assert!(r.record(early).is_empty());
        assert_eq!(r.record(process(101, 100)).len(), 2);
        assert!(r.dropped.contains(r"C:\x\late.dll"));
        assert!(r.record(Event::Inject { ms: 0, pid: 100, target: 101 }).is_empty());
        assert_eq!(r.record(Event::Inject { ms: 0, pid: 100, target: 50 }).len(), 1);
        assert_eq!(r.record(Event::Dns { ms: 0, pid: 50, name: "c2.example".into() }).len(), 1, "injected processes count");
        assert!(r.record(process(100, 1)).is_empty());
        assert!(r.record(Event::Wmi { ms: 0, pid: 100, query: "q".into() }).is_empty());
    }
}
