use crate::{fsx, Env};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub language: Option<String>,
    pub theme: String,
    pub download_dir: Option<PathBuf>,
    pub live_quota: BTreeSet<String>,
    pub project_dirs: Vec<PathBuf>,
    pub check_updates: bool,
    pub tool_dirs: std::collections::BTreeMap<String, PathBuf>,
    pub show_art: bool,
    pub vt_auto: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: None,
            theme: "dark".into(),
            download_dir: None,
            live_quota: BTreeSet::new(),
            project_dirs: Vec::new(),
            check_updates: true,
            tool_dirs: Default::default(),
            show_art: true,
            vt_auto: false,
        }
    }
}

impl Settings {
    pub fn load(env: &Env) -> Result<Self> {
        fsx::read_json(&env.data.join("settings.json"))
    }

    pub fn save(&self, env: &Env) -> Result<()> {
        fsx::write_json(&env.data.join("settings.json"), self)
    }

    fn downloads(&self, env: &Env) -> PathBuf {
        self.download_dir.clone().unwrap_or_else(|| env.data.clone())
    }

    pub fn models_dir(&self, env: &Env) -> PathBuf {
        self.downloads(env).join("models")
    }

    pub fn tools_dir(&self, env: &Env) -> PathBuf {
        self.downloads(env).join("tools")
    }
}
