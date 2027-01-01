use crate::{fail, State};
use serde::Serialize;
use std::collections::BTreeMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const LOG_LINES: usize = 60;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: u64,
    pub key: String,
    pub title: String,
    pub status: &'static str,
    pub done: u64,
    pub total: u64,
    pub log: Vec<String>,
}

struct Entry {
    job: Job,
    cancel: Arc<AtomicBool>,
    sent: Instant,
}

#[derive(Default)]
pub struct Jobs {
    entries: Mutex<BTreeMap<u64, Entry>>,
    next: AtomicU64,
}

#[derive(Clone)]
pub struct Handle {
    app: AppHandle,
    id: u64,
    pub cancel: Arc<AtomicBool>,
}

impl Handle {
    fn update(&self, force: bool, change: impl FnOnce(&mut Job)) {
        let state = self.app.state::<State>();
        let mut entries = state.jobs.entries.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = entries.get_mut(&self.id) else { return };
        change(&mut entry.job);
        if force || entry.sent.elapsed() > Duration::from_millis(250) {
            entry.sent = Instant::now();
            let _ = self.app.emit("job", entry.job.clone());
        }
    }

    pub fn log(&self, line: impl Into<String>) {
        let line = line.into();
        self.update(false, |job| {
            job.log.push(line);
            if job.log.len() > LOG_LINES {
                job.log.remove(0);
            }
        });
    }

    pub fn progress(&self, done: u64, total: u64) {
        self.update(false, |job| {
            job.done = done;
            job.total = total;
        });
    }
}

pub fn spawn<F, Fut>(app: &AppHandle, key: String, title: String, work: F) -> Result<u64, String>
where
    F: FnOnce(Handle) -> Fut,
    Fut: Future<Output = anyhow::Result<()>> + Send + 'static,
{
    let state = app.state::<State>();
    let cancel = Arc::new(AtomicBool::new(false));
    let id = {
        let mut entries = state.jobs.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(running) = entries.values().find(|e| e.job.key == key && e.job.status == "running") {
            return Ok(running.job.id);
        }
        let id = state.jobs.next.fetch_add(1, Ordering::SeqCst) + 1;
        let job = Job { id, key, title, status: "running", done: 0, total: 0, log: Vec::new() };
        let _ = app.emit("job", job.clone());
        entries.insert(id, Entry { job, cancel: cancel.clone(), sent: Instant::now() });
        id
    };
    let handle = Handle { app: app.clone(), id, cancel };
    let future = work(handle.clone());
    tauri::async_runtime::spawn(async move {
        let result = future.await;
        let cancelled = handle.cancel.load(Ordering::SeqCst);
        handle.update(true, |job| match result {
            Ok(()) => job.status = "done",
            Err(e) => {
                job.status = if cancelled { "cancelled" } else { "failed" };
                job.log.push(fail(e));
            }
        });
    });
    Ok(id)
}

#[tauri::command]
pub async fn jobs_list(state: tauri::State<'_, State>) -> Result<Vec<Job>, String> {
    let entries = state.jobs.entries.lock().map_err(fail)?;
    Ok(entries.values().rev().map(|e| e.job.clone()).collect())
}

#[tauri::command]
pub async fn job_cancel(state: tauri::State<'_, State>, id: u64) -> Result<(), String> {
    if let Some(entry) = state.jobs.entries.lock().map_err(fail)?.get(&id) {
        entry.cancel.store(true, Ordering::SeqCst);
    }
    Ok(())
}
