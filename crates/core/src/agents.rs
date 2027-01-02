use crate::mcpcfg::Format;
use crate::{proc, Env};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum AgentId {
    ClaudeCode,
    Codex,
    Opencode,
    Antigravity,
    AntigravityIde,
    Freepi,
    FreepiDesktop,
}

impl AgentId {
    pub const ALL: [AgentId; 7] = [
        AgentId::ClaudeCode,
        AgentId::Codex,
        AgentId::Opencode,
        AgentId::Antigravity,
        AgentId::AntigravityIde,
        AgentId::Freepi,
        AgentId::FreepiDesktop,
    ];

    pub fn key(self) -> &'static str {
        match self {
            AgentId::ClaudeCode => "claude-code",
            AgentId::Codex => "codex",
            AgentId::Opencode => "opencode",
            AgentId::Antigravity => "antigravity",
            AgentId::AntigravityIde => "antigravity-ide",
            AgentId::Freepi => "freepi",
            AgentId::FreepiDesktop => "freepi-desktop",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            AgentId::ClaudeCode => "Claude Code",
            AgentId::Codex => "Codex",
            AgentId::Opencode => "OpenCode",
            AgentId::Antigravity => "Antigravity",
            AgentId::AntigravityIde => "Antigravity IDE",
            AgentId::Freepi => "Freepi",
            AgentId::FreepiDesktop => "Freepi Desktop",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.key() == key)
    }

    pub fn mcp_format(self) -> Format {
        match self {
            AgentId::Codex => Format::CodexToml,
            AgentId::Opencode => Format::OpenCode,
            AgentId::FreepiDesktop => Format::Cordis,
            _ => Format::McpServers,
        }
    }

    pub fn mcp_path(self, env: &Env) -> PathBuf {
        match self {
            AgentId::ClaudeCode => env.home.join(".claude.json"),
            AgentId::Codex => env.codex_home.join("config.toml"),
            AgentId::Opencode => {
                let dir = env.home.join(".config/opencode");
                let jsonc = dir.join("opencode.jsonc");
                if jsonc.exists() {
                    jsonc
                } else {
                    dir.join("opencode.json")
                }
            }
            AgentId::Antigravity | AgentId::AntigravityIde => env.home.join(".gemini/config/mcp_config.json"),
            AgentId::Freepi => env.home.join(".free-pi/agent/mcp.json"),
            AgentId::FreepiDesktop => env.home.join(".dsh/profiles/desktop/cordis.patch.yml"),
        }
    }

    pub fn rules_path(self, env: &Env) -> PathBuf {
        match self {
            AgentId::ClaudeCode => env.home.join(".claude/CLAUDE.md"),
            AgentId::Codex => env.codex_home.join("AGENTS.md"),
            AgentId::Opencode => env.home.join(".config/opencode/AGENTS.md"),
            AgentId::Antigravity | AgentId::AntigravityIde => env.home.join(".gemini/GEMINI.md"),
            AgentId::Freepi => env.home.join(".free-pi/agent/AGENTS.md"),
            AgentId::FreepiDesktop => env.home.join(".dsh/AGENTS.md"),
        }
    }

    pub fn detect(self, env: &Env) -> bool {
        let programs = env.local_app_data.join("Programs");
        match self {
            AgentId::ClaudeCode => {
                env.home.join(".claude").is_dir() || proc::which("claude").is_some()
            }
            AgentId::Codex => env.codex_home.is_dir() || proc::which("codex").is_some(),
            AgentId::Opencode => {
                env.home.join(".config/opencode").is_dir() || proc::which("opencode").is_some()
            }
            AgentId::Antigravity => {
                env.home.join(".gemini/antigravity").is_dir() || programs.join("Antigravity").is_dir()
            }
            AgentId::AntigravityIde => {
                env.home.join(".antigravity-ide").is_dir() || programs.join("Antigravity IDE").is_dir()
            }
            AgentId::Freepi => {
                env.home.join(".free-pi/agent").is_dir() || proc::which("free-pi-cli").is_some()
            }
            AgentId::FreepiDesktop => {
                env.home.join(".dsh/profiles/desktop").is_dir() || env.local_app_data.join("Programs/Freepi Desktop").is_dir()
            }
        }
    }
}

pub fn claude_desktop_dirs(env: &Env) -> Vec<PathBuf> {
    let mut dirs = vec![env.home.join("AppData/Roaming/Claude")];
    let roots = [
        (env.local_app_data.join("Claude-Data"), "claude", ""),
        (env.local_app_data.join("Packages"), "Claude_", "LocalCache/Roaming/Claude"),
    ];
    for (root, prefix, tail) in roots {
        for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(prefix) {
                dirs.push(entry.path().join(tail));
            }
        }
    }
    dirs
}

#[derive(Serialize, Clone, Debug)]
pub struct AgentInfo {
    pub id: AgentId,
    pub name: &'static str,
    pub installed: bool,
    pub mcp_path: PathBuf,
    pub rules_path: PathBuf,
}

pub fn list(env: &Env) -> Vec<AgentInfo> {
    AgentId::ALL
        .into_iter()
        .map(|id| AgentInfo {
            id,
            name: id.name(),
            installed: id.detect(env),
            mcp_path: id.mcp_path(env),
            rules_path: id.rules_path(env),
        })
        .collect()
}
