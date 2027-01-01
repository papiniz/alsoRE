use crate::Env;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub fn read_opt(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("path has no parent folder")?;
    std::fs::create_dir_all(parent)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = parent.join(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("cannot write {}", path.display()));
    }
    Ok(())
}

pub fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> Result<T> {
    match read_opt(path)? {
        Some(text) => serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .with_context(|| format!("invalid JSON in {}", path.display())),
        None => Ok(T::default()),
    }
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    write_atomic(path, serde_json::to_string_pretty(value)?.as_bytes())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Backup {
    pub id: String,
    pub path: PathBuf,
    pub existed: bool,
    pub time: i64,
    pub reason: String,
}

fn backup_root(env: &Env) -> PathBuf {
    env.data.join("backups")
}

pub fn write_tracked(env: &Env, path: &Path, new: Option<&str>, reason: &str) -> Result<Option<String>> {
    static N: AtomicU32 = AtomicU32::new(0);
    let old = read_opt(path)?;
    if old.as_deref() == new {
        return Ok(None);
    }
    let now = chrono::Utc::now();
    let id = format!("{}-{:03}", now.timestamp_millis(), N.fetch_add(1, Ordering::SeqCst) % 1000);
    let dir = backup_root(env).join(&id);
    std::fs::create_dir_all(&dir)?;
    if let Some(old) = &old {
        std::fs::write(dir.join("content"), old)?;
    }
    write_json(
        &dir.join("meta.json"),
        &Backup {
            id: id.clone(),
            path: path.to_path_buf(),
            existed: old.is_some(),
            time: now.timestamp(),
            reason: reason.to_string(),
        },
    )?;
    match new {
        Some(text) => write_atomic(path, text.as_bytes())?,
        None => std::fs::remove_file(path)?,
    }
    Ok(Some(id))
}

pub fn list_backups(env: &Env) -> Result<Vec<Backup>> {
    let Ok(entries) = std::fs::read_dir(backup_root(env)) else {
        return Ok(Vec::new());
    };
    let mut out: Vec<Backup> = entries
        .flatten()
        .filter_map(|e| read_opt(&e.path().join("meta.json")).ok().flatten())
        .filter_map(|text| serde_json::from_str(&text).ok())
        .collect();
    out.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(out)
}

pub fn restore(env: &Env, id: &str) -> Result<()> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit() || c == '-') {
        bail!("invalid backup id");
    }
    let dir = backup_root(env).join(id);
    let meta: Backup = serde_json::from_str(&std::fs::read_to_string(dir.join("meta.json"))?)?;
    let content = if meta.existed {
        Some(std::fs::read_to_string(dir.join("content"))?)
    } else {
        None
    };
    if content.is_none() && !meta.path.exists() {
        return Ok(());
    }
    write_tracked(env, &meta.path, content.as_deref(), "restore")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_then_restore_returns_original() {
        let env = crate::paths::temp_env("fsx");
        let file = env.home.join("a.txt");
        std::fs::write(&file, "one").unwrap();
        let id = write_tracked(&env, &file, Some("two"), "t").unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "two");
        restore(&env, &id).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "one");
    }

    #[test]
    fn restoring_a_created_file_removes_it() {
        let env = crate::paths::temp_env("fsx-new");
        let file = env.home.join("sub/new.txt");
        let id = write_tracked(&env, &file, Some("x"), "t").unwrap().unwrap();
        restore(&env, &id).unwrap();
        assert!(!file.exists());
        assert!(write_tracked(&env, &file, None, "t").unwrap().is_none());
    }
}
