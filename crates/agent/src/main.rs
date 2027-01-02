mod decoys;
mod fake;
mod kernel;
mod machine;
mod record;
mod sample;
mod tls_info;
mod trace;

use anyhow::{Context, Result};
use re_events::{Config, Event, Status};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos};

const ADAPTER_MAC: &str = "D4-BE-D9-4A-1C-7E";

fn status(out: &Path, phase: &str, elapsed: u64, total: u64) {
    let status = Status { phase: phase.into(), elapsed, total };
    if let Ok(text) = serde_json::to_string(&status) {
        let _ = std::fs::write(out.join("status.json"), text);
    }
}

#[derive(Default)]
struct Keep {
    seen: HashSet<(String, String)>,
    files: Vec<(String, Vec<u8>)>,
    bytes: usize,
}

impl Keep {
    fn collect(&mut self, paths: &[String], sink: &trace::Sink) {
        for path in paths {
            let Ok(meta) = std::fs::metadata(path) else { continue };
            if !meta.is_file() || meta.len() == 0 || meta.len() > 50_000_000 || self.seen.len() >= 500 {
                continue;
            }
            let Ok(data) = std::fs::read(path) else { continue };
            let sha256 = format!("{:x}", Sha256::digest(&data));
            if !self.seen.insert((path.clone(), sha256.clone())) {
                continue;
            }
            let program = data.starts_with(b"MZ");
            let size = data.len() as u64;
            let saved = self.bytes + data.len() <= 200_000_000;
            if saved {
                let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.bytes += data.len();
                self.files.push((format!("{}_{name}", &sha256[..12]), data));
            }
            sink.send(Event::Drop { ms: sink.ms(), path: path.clone(), size, sha256, program, saved });
        }
    }

    fn save(&self, target: &Path) -> Result<()> {
        if self.files.is_empty() {
            return Ok(());
        }
        let mut zip = zip::ZipWriter::new(std::fs::File::create(target)?);
        let options = zip::write::SimpleFileOptions::default().with_aes_encryption(zip::AesMode::Aes256, "infected");
        let mut names = HashSet::new();
        for (name, data) in &self.files {
            if names.insert(name) {
                zip.start_file(name.as_str(), options)?;
                zip.write_all(data)?;
            }
        }
        zip.finish()?;
        Ok(())
    }
}

fn fidget(last: &mut (i32, i32), tick: u64) {
    let mut at = POINT { x: 0, y: 0 };
    unsafe {
        if GetCursorPos(&mut at) != 0 && (at.x, at.y) == *last {
            SetCursorPos(at.x + if tick.is_multiple_of(2) { 37 } else { -37 }, at.y + if tick % 4 < 2 { 11 } else { -11 });
            GetCursorPos(&mut at);
        }
    }
    *last = (at.x, at.y);
}

fn log_connections(after: u64, sink: &trace::Sink) -> u64 {
    let (found, newest) = machine::connections(after);
    for c in found {
        sink.send(Event::Connect { ms: sink.ms(), pid: c.pid, ip: c.ip, port: c.port, udp: c.udp, local: c.local });
    }
    newest
}

fn monitor(config: &Path, out: &Path) -> Result<()> {
    let config: Config = serde_json::from_str(&std::fs::read_to_string(config)?)?;
    status(out, "preparing", 0, config.seconds);
    let (sender, receiver) = channel();
    let sink = trace::Sink::new(sender);
    let mut log = std::io::BufWriter::new(std::fs::File::create(out.join("events.jsonl"))?);
    let recorder = Arc::new(Mutex::new(record::Recorder::new(std::process::id(), HashSet::new())));
    let work = std::env::temp_dir();

    machine::script_logging();
    if config.hide_vm {
        machine::disguise();
    }
    let mut kernel_watch = None;
    if config.kernel {
        let package = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("kernel"))).unwrap_or_default();
        match kernel::load(&package) {
            Ok(()) => {
                kernel_watch = kernel::watch(sink.clone());
                sink.note("kernel monitor: running");
            }
            Err(e) => sink.note(format!("kernel monitor: {e}")),
        }
    }
    let decoys = Arc::new(decoys::plant(&config.profile));
    if let Some(address) = &decoys.clipboard {
        machine::clipboard_set(address);
    }
    let mut interface = None;
    let mut internet = None;
    let capture = out.join("capture.etl");
    if let Err(e) = machine::run("pktmon", &["start", "--capture", "--pkt-size", "0", "--file-name", &capture.to_string_lossy()]) {
        sink.note(format!("packet capture: {e}"));
    }
    if config.fake_network {
        match machine::network(&work, fake::ADDRESS, ADAPTER_MAC) {
            Ok(index) => interface = Some(index),
            Err(e) => sink.note(format!("fake network: {e}")),
        }
        let net = fake::Internet::new(sink.clone(), decoys.clone())?;
        net.start().context("fake network")?;
        let certificate = work.join("root.cer");
        std::fs::write(&certificate, &net.certificate)?;
        if let Err(e) = machine::run("certutil", &["-addstore", "-f", "Root", &certificate.to_string_lossy()]) {
            sink.note(format!("certificate: {e}"));
        }
        let _ = std::fs::remove_file(certificate);
        internet = Some(net);
    }
    let mut claimed = HashSet::new();
    if let Some(interface) = &interface {
        for ip in config.addresses.iter().filter_map(|a| a.parse::<Ipv4Addr>().ok()).filter(|ip| machine::is_public(*ip)).take(100) {
            if claimed.insert(ip) {
                let _ = machine::claim(interface, ip);
            }
        }
    }

    let before = machine::autostarts();
    if let Err(e) = machine::audit_connections() {
        sink.note(format!("connection log: {e}"));
    }
    let mut record_number = machine::connections(0).1;
    let traces = trace::Traces::start(&sink);
    if !traces.working() {
        sink.note("tracing is incomplete: the monitor needs administrator rights");
    }

    let done = Arc::new(AtomicBool::new(false));
    let writer = {
        let (recorder, done, internet) = (recorder.clone(), done.clone(), internet);
        thread::spawn(move || loop {
            let event = match receiver.recv_timeout(Duration::from_millis(500)) {
                Ok(event) => event,
                Err(RecvTimeoutError::Timeout) if !done.load(Ordering::SeqCst) => {
                    let _ = log.flush();
                    continue;
                }
                Err(_) => break,
            };
            if let (Event::Connect { ip, port, udp: false, .. }, Some(net)) = (&event, &internet) {
                if let (Ok(ip), Some(interface)) = (ip.parse::<Ipv4Addr>(), &interface) {
                    if machine::is_public(ip) && claimed.len() < 200 && claimed.insert(ip) {
                        let _ = machine::claim(interface, ip);
                    }
                    if !ip.is_loopback() {
                        net.listen(*port);
                    }
                }
            }
            let Ok(ready) = recorder.lock().map(|mut r| r.record(event)) else { break };
            for line in ready.iter().filter_map(|e| serde_json::to_string(e).ok()) {
                let _ = writeln!(log, "{line}");
            }
        })
    };

    thread::sleep(Duration::from_secs(2));
    let source = PathBuf::from(&config.sample);
    let name = source.file_name().context("no sample name")?;
    let downloads = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Downloads");
    std::fs::create_dir_all(&downloads)?;
    let target = downloads.join(name);
    std::fs::copy(&source, &target).context("cannot copy the sample")?;
    let child = sample::start(&target.to_string_lossy())?;
    if let Ok(mut r) = recorder.lock() {
        r.sample = child.pid;
    }
    sink.send(Event::Sample { ms: sink.ms(), pid: child.pid });
    child.resume();

    let started = Instant::now();
    let mut keep = Keep::default();
    let mut mouse = (0, 0);
    let mut tick = 0;
    while started.elapsed().as_secs() < config.seconds && !out.join("stop").exists() {
        thread::sleep(Duration::from_secs(1));
        tick += 1;
        record_number = log_connections(record_number, &sink);
        let paths: Vec<String> = recorder.lock().map(|r| r.dropped.iter().cloned().collect()).unwrap_or_default();
        keep.collect(&paths, &sink);
        if config.hide_vm && tick % 3 == 0 {
            fidget(&mut mouse, tick);
        }
        status(out, "running", started.elapsed().as_secs(), config.seconds);
    }

    status(out, "finishing", started.elapsed().as_secs(), config.seconds);
    log_connections(record_number, &sink);
    let after = machine::autostarts();
    for (place, entry) in after.difference(&before) {
        sink.send(Event::Persist { ms: sink.ms(), place: place.clone(), entry: entry.clone() });
    }
    let paths: Vec<String> = recorder.lock().map(|r| r.dropped.iter().cloned().collect()).unwrap_or_default();
    keep.collect(&paths, &sink);
    if let Err(e) = keep.save(&out.join("dropped.zip")) {
        sink.note(format!("dropped files: {e}"));
    }
    let _ = machine::run("pktmon", &["stop"]);
    if machine::run("pktmon", &["etl2pcap", &capture.to_string_lossy(), "--out", &out.join("capture.pcapng").to_string_lossy()]).is_ok() {
        let _ = std::fs::remove_file(&capture);
    }
    if let Some(before) = &decoys.clipboard {
        let after = machine::clipboard_get();
        if after.trim() != before {
            sink.send(Event::Clipboard { ms: sink.ms(), before: before.clone(), after: after.trim().to_string() });
        }
    }
    thread::sleep(Duration::from_secs(4));
    if let Some(watch) = kernel_watch {
        watch.stop();
    }
    traces.stop();
    done.store(true, Ordering::SeqCst);
    let _ = writer.join();
    status(out, "done", started.elapsed().as_secs(), config.seconds);
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(config), Some(out)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: agent <config.json> <output folder>");
        std::process::exit(2);
    };
    let out = PathBuf::from(out);
    if let Err(e) = monitor(Path::new(config), &out) {
        let note = Event::Note { ms: 0, text: format!("the monitor stopped: {e:#}") };
        if let (Ok(line), Ok(mut log)) = (serde_json::to_string(&note), std::fs::OpenOptions::new().create(true).append(true).open(out.join("events.jsonl"))) {
            let _ = writeln!(log, "{line}");
        }
        status(&out, "failed", 0, 0);
        std::process::exit(1);
    }
}
