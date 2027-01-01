use anyhow::{Context, Result};
use std::path::PathBuf;

pub const APP_ID: &str = "dev.alsore.app";
const OLD_APP_ID: &str = "dev.reworkbench.desktop";

#[derive(Clone, Debug)]
pub struct Env {
    pub home: PathBuf,
    pub data: PathBuf,
    pub codex_home: PathBuf,
    pub local_app_data: PathBuf,
}

impl Env {
    pub fn system() -> Result<Self> {
        let sandbox = std::env::var_os("RE_HOME").map(PathBuf::from);
        let home = match &sandbox {
            Some(dir) => dir.clone(),
            None => dirs::home_dir().context("home directory not found")?,
        };
        let data = match std::env::var_os("RE_DATA_DIR") {
            Some(dir) => PathBuf::from(dir),
            None => dirs::data_dir()
                .context("application data directory not found")?
                .join(APP_ID),
        };
        let codex_home = std::env::var_os("CODEX_HOME")
            .filter(|_| sandbox.is_none())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".codex"));
        let local_app_data = dirs::data_local_dir().unwrap_or_else(|| home.join("AppData/Local"));
        Ok(Self { home, data, codex_home, local_app_data })
    }

    pub fn migrate(&self) {
        if let Some(parent) = self.data.parent() {
            let old = parent.join(OLD_APP_ID);
            if self.data.file_name().is_some_and(|n| n == APP_ID) && old.is_dir() && !self.data.exists() {
                let _ = std::fs::rename(old, &self.data);
            }
        }
    }

    pub fn rooted(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            data: root.join("data"),
            codex_home: root.join(".codex"),
            local_app_data: root.join("local"),
            home: root,
        }
    }
}

#[cfg(test)]
pub(crate) fn temp_env(tag: &str) -> Env {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "re-core-{}-{}-{}",
        tag,
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Env::rooted(dir)
}
