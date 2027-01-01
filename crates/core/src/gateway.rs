use crate::agents::AgentId;
use crate::mcpcfg::McpSpec;
use crate::{fsx, Env};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const SERVER_NAME: &str = "re-gateway";
pub const DEFAULT_MAX_CHARS: usize = 6000;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Route {
    pub spec: McpSpec,
    pub agents: BTreeSet<AgentId>,
    #[serde(default)]
    pub cacheable: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct GatewayConfig {
    pub max_chars: usize,
    pub servers: BTreeMap<String, Route>,
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self { max_chars: DEFAULT_MAX_CHARS, servers: BTreeMap::new() }
    }
}

impl GatewayConfig {
    pub fn load(env: &Env) -> Result<Self> {
        fsx::read_json(&env.data.join("gateway.json"))
    }

    pub fn save(&self, env: &Env) -> Result<()> {
        fsx::write_json(&env.data.join("gateway.json"), self)
    }
}

pub fn group(agent: AgentId) -> AgentId {
    match agent {
        AgentId::AntigravityIde => AgentId::Antigravity,
        other => other,
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Stats {
    pub calls: u64,
    pub chars_in: u64,
    pub chars_out: u64,
    pub schema_chars_full: u64,
    pub schema_chars_gateway: u64,
    pub updated: i64,
}

pub fn total_stats(env: &Env) -> Stats {
    let mut total = Stats::default();
    let Ok(entries) = std::fs::read_dir(env.data.join("gateway-stats")) else {
        return total;
    };
    for entry in entries.flatten() {
        let Ok(s) = fsx::read_json::<Stats>(&entry.path()) else { continue };
        total.calls += s.calls;
        total.chars_in += s.chars_in;
        total.chars_out += s.chars_out;
        if s.updated >= total.updated && s.schema_chars_full > 0 {
            total.schema_chars_full = s.schema_chars_full;
            total.schema_chars_gateway = s.schema_chars_gateway;
        }
        total.updated = total.updated.max(s.updated);
    }
    total
}
