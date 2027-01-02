use crate::machine;
use crate::trace::{Sink, Volumes};
use re_events::Event;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::IO::DeviceIoControl;

const IOCTL_READ: u32 = 0x0022_6000;
const HEADER: usize = 32;
const SERVICE: &str = "AlsoreMon";

const PROCESS_START: u32 = 1;
const REMOTE_THREAD: u32 = 3;
const IMAGE_LOAD: u32 = 4;
const REGISTRY_SET: u32 = 5;
const DROPPED: u32 = 6;

pub struct Watch {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

impl Watch {
    pub fn stop(self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.handle.join();
    }
}

fn open() -> Option<isize> {
    let path: Vec<u16> = "\\\\.\\AlsoreMon".encode_utf16().chain([0]).collect();
    let handle = unsafe { CreateFileW(path.as_ptr(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
    (handle != INVALID_HANDLE_VALUE).then_some(handle as isize)
}

pub fn load(package: &Path) -> Result<(), String> {
    if open().is_some() {
        return Ok(());
    }
    let work = std::env::temp_dir().join("k7");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    for name in ["alsore_mon.sys", "alsore_mon.inf", "alsore_mon.cat"] {
        std::fs::copy(package.join(name), work.join(name)).map_err(|e| format!("{name}: {e}"))?;
    }
    let inf = work.join("alsore_mon.inf").to_string_lossy().into_owned();
    machine::run("pnputil", &["/add-driver", &inf, "/install"]).map_err(|e| format!("pnputil: {e}"))?;
    machine::run("rundll32.exe", &["setupapi.dll,InstallHinfSection", "DefaultInstall", "132", &inf]).map_err(|e| format!("install: {e}"))?;
    thread::sleep(Duration::from_secs(2));
    machine::run("sc", &["start", SERVICE]).map_err(|e| format!("sc start: {e}"))?;
    open().map(|_| ()).ok_or_else(|| "the driver started but its device cannot be opened".to_string())
}

fn readable(nt: &str, volumes: &Volumes) -> String {
    let path = nt.strip_prefix("\\??\\").unwrap_or(nt);
    volumes.dos(path)
}

fn translate(kind: u32, pid: u32, other: u32, text: &str, sink: &Sink, volumes: &Volumes) {
    let ms = sink.ms();
    let (first, second) = text.split_once('|').unwrap_or((text, ""));
    match kind {
        PROCESS_START => sink.send(Event::Kernel { ms, pid, ppid: other, image: readable(first, volumes) }),
        REMOTE_THREAD => sink.send(Event::Inject { ms, pid, target: other }),
        IMAGE_LOAD if other == 1 => sink.send(Event::Driver { ms, path: readable(first, volumes) }),
        IMAGE_LOAD => sink.send(Event::Image { ms, pid, path: readable(first, volumes) }),
        REGISTRY_SET => {
            let (value, data) = second.split_once('=').unwrap_or((second, ""));
            sink.send(Event::Reg { ms, pid, delete: false, key: first.to_string(), value: value.to_string(), data: data.to_string() });
        }
        DROPPED => sink.note(format!("kernel monitor: {other} events were dropped because the queue was full")),
        _ => {}
    }
}

fn parse(buffer: &[u8], sink: &Sink, volumes: &Volumes) {
    let word = |at: usize| u32::from_le_bytes(buffer[at..at + 4].try_into().unwrap());
    let mut at = 0;
    while at + HEADER <= buffer.len() {
        let size = word(at) as usize;
        if size < HEADER || at + size > buffer.len() {
            break;
        }
        let bytes = (word(at + 24) as usize).min(size - HEADER);
        let text: Vec<u16> = buffer[at + HEADER..at + HEADER + bytes].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        translate(word(at + 4), word(at + 16), word(at + 20), &String::from_utf16_lossy(&text), sink, volumes);
        at += size;
    }
}

pub fn watch(sink: Sink) -> Option<Watch> {
    let handle = open()?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let join = thread::spawn(move || {
        let volumes = Volumes::read();
        let mut buffer = vec![0u8; 1 << 16];
        let device = handle as *mut std::ffi::c_void;
        loop {
            let mut got = 0u32;
            let ok = unsafe { DeviceIoControl(device, IOCTL_READ, std::ptr::null(), 0, buffer.as_mut_ptr().cast(), buffer.len() as u32, &mut got, std::ptr::null_mut()) };
            if ok != 0 && got > 0 {
                parse(&buffer[..got as usize], &sink, &volumes);
                continue;
            }
            if flag.load(Ordering::SeqCst) {
                break;
            }
            thread::sleep(Duration::from_millis(150));
        }
        unsafe { CloseHandle(device) };
    });
    Some(Watch { stop, handle: join })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn record(kind: u32, pid: u32, other: u32, text: &str) -> Vec<u8> {
        let units: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let size = (HEADER + units.len()).div_ceil(8) * 8;
        let mut out = vec![0u8; size];
        out[0..4].copy_from_slice(&(size as u32).to_le_bytes());
        out[4..8].copy_from_slice(&kind.to_le_bytes());
        out[16..20].copy_from_slice(&pid.to_le_bytes());
        out[20..24].copy_from_slice(&other.to_le_bytes());
        out[24..28].copy_from_slice(&(units.len() as u32).to_le_bytes());
        out[HEADER..HEADER + units.len()].copy_from_slice(&units);
        out
    }

    #[test]
    fn reads_the_drivers_records_into_events() {
        let (sender, receiver) = channel();
        let sink = Sink::new(sender);
        let mut buffer = record(PROCESS_START, 10, 4, "\\??\\C:\\Temp\\a.exe|a.exe /x");
        buffer.extend(record(REMOTE_THREAD, 10, 20, ""));
        buffer.extend(record(IMAGE_LOAD, 0, 1, "\\SystemRoot\\drivers\\evil.sys"));
        buffer.extend(record(REGISTRY_SET, 10, 0, "\\REGISTRY\\MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run|Updater=C:\\a.exe"));
        parse(&buffer, &sink, &Volumes::read());
        let events: Vec<Event> = receiver.try_iter().collect();
        assert_eq!(events.len(), 4);
        assert!(matches!(&events[0], Event::Kernel { pid: 10, ppid: 4, image, .. } if image.ends_with("Temp\\a.exe")));
        assert!(matches!(events[1], Event::Inject { pid: 10, target: 20, .. }));
        assert!(matches!(&events[2], Event::Driver { path, .. } if path.contains("evil.sys")));
        assert!(matches!(&events[3], Event::Reg { value, data, .. } if value == "Updater" && data == "C:\\a.exe"));
    }

    #[test]
    fn ignores_a_truncated_record() {
        let (sender, receiver) = channel();
        let mut buffer = record(PROCESS_START, 1, 2, "x");
        buffer.truncate(buffer.len() - 4);
        parse(&buffer, &Sink::new(sender), &Volumes::read());
        assert!(receiver.try_iter().next().is_none());
    }
}
