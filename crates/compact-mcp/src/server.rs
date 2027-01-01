use crate::compact::{squeeze, Pages};
use re_core::agents::AgentId;
use re_core::gateway::{self, GatewayConfig, Route, Stats};
use re_core::mcpclient::Downstream;
use re_core::Env;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

pub struct Server {
    env: Env,
    agent: Option<AgentId>,
    running: BTreeMap<String, Downstream>,
    pages: Pages,
    cache: HashMap<(String, String), Value>,
    stats: Stats,
    stats_file: std::path::PathBuf,
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str], read_only: bool) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required },
        "annotations": { "readOnlyHint": read_only }
    })
}

pub fn own_tools() -> Vec<Value> {
    let call_args = json!({
        "tool": { "type": "string", "description": "server.tool, as returned by re_search_tools" },
        "arguments": { "type": "object" }
    });
    vec![
        tool("re_search_tools", "Find reverse engineering tools by keyword. Empty query lists servers.",
             json!({ "query": { "type": "string" } }), &[], true),
        tool("re_tool_schema", "Get the argument schema of one tool.",
             json!({ "tool": { "type": "string" } }), &["tool"], true),
        tool("re_read", "Run a tool that only reads. Output is compacted and paged.",
             call_args.clone(), &["tool"], true),
        tool("re_call", "Run any tool, including ones that change the database or debugger state.",
             call_args, &["tool"], false),
        tool("re_more", "Read another page of a long result.",
             json!({ "handle": { "type": "integer" }, "page": { "type": "integer" } }), &["handle", "page"], true),
    ]
}

fn text_result(text: String, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

fn is_read_only(tool: &Value) -> bool {
    tool["annotations"]["readOnlyHint"].as_bool() == Some(true)
}

impl Server {
    pub fn new(env: Env, agent: Option<AgentId>) -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let stats_file = env.data.join("gateway-stats").join(format!("{}-{stamp}.json", std::process::id()));
        Self {
            env,
            agent,
            running: BTreeMap::new(),
            pages: Pages::default(),
            cache: HashMap::new(),
            stats: Stats::default(),
            stats_file,
        }
    }

    fn config(&self) -> GatewayConfig {
        let mut config = GatewayConfig::load(&self.env).unwrap_or_default();
        if let Some(agent) = self.agent {
            config.servers.retain(|_, route| route.agents.iter().any(|a| gateway::group(*a) == gateway::group(agent)));
        }
        config
    }

    fn server(&mut self, name: &str, route: &Route) -> Result<&mut Downstream, String> {
        if self.running.get_mut(name).is_some_and(|s| !s.alive()) {
            self.running.remove(name);
        }
        if !self.running.contains_key(name) {
            let started = Downstream::start(&route.spec).map_err(|e| format!("{name}: {e}"))?;
            self.running.insert(name.to_string(), started);
        }
        self.running.get_mut(name).ok_or_else(|| "server unavailable".to_string())
    }

    fn search(&mut self, query: &str) -> String {
        let config = self.config();
        if config.servers.is_empty() {
            return "No servers are routed through the gateway. Add one from the MCP pool in the app.".into();
        }
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
        if words.is_empty() {
            let names: Vec<&str> = config.servers.keys().map(String::as_str).collect();
            return format!("Servers: {}. Search with keywords such as decompile, xref or breakpoint.", names.join(", "));
        }
        let mut hits: Vec<(usize, String)> = Vec::new();
        let mut errors = Vec::new();
        let mut full = 0;
        for (name, route) in &config.servers {
            let server = match self.server(name, route) {
                Ok(s) => s,
                Err(e) => {
                    errors.push(e);
                    continue;
                }
            };
            for t in &server.tools {
                full += t.to_string().len();
                let tool_name = t["name"].as_str().unwrap_or("");
                let summary = t["description"].as_str().unwrap_or("").lines().next().unwrap_or("");
                let lower_name = tool_name.to_lowercase();
                let lower = summary.to_lowercase();
                let score: usize = words
                    .iter()
                    .map(|w| 2 * usize::from(lower_name.contains(w)) + usize::from(lower.contains(w)))
                    .sum();
                if score > 0 {
                    let flag = if is_read_only(t) { " (read)" } else { "" };
                    let short: String = summary.chars().take(100).collect();
                    hits.push((score, format!("{name}.{tool_name}{flag}: {short}")));
                }
            }
        }
        self.stats.schema_chars_full = full as u64;
        self.stats.schema_chars_gateway = own_tools().iter().map(|t| t.to_string().len() as u64).sum();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        hits.truncate(15);
        let mut out: Vec<String> = hits.into_iter().map(|h| h.1).collect();
        if out.is_empty() {
            out.push("No matching tool.".into());
        }
        out.extend(errors);
        out.join("\n")
    }

    fn split(&self, full: &str) -> Result<(String, String, Route), String> {
        let (server, tool) = full.split_once('.').ok_or("tool must look like server.tool")?;
        let route = self.config().servers.remove(server).ok_or_else(|| format!("unknown server {server}"))?;
        Ok((server.to_string(), tool.to_string(), route))
    }

    fn schema(&mut self, full: &str) -> Result<String, String> {
        let (name, tool, route) = self.split(full)?;
        let server = self.server(&name, &route)?;
        let found = server.tools.iter().find(|t| t["name"] == tool.as_str()).ok_or("unknown tool")?;
        Ok(json!({ "description": found["description"], "inputSchema": found["inputSchema"] }).to_string())
    }

    fn run(&mut self, full: &str, arguments: Value, read_only_call: bool) -> Result<Value, String> {
        let (name, tool, route) = self.split(full)?;
        let max = self.config().max_chars;
        let read_only = {
            let server = self.server(&name, &route)?;
            let found = server.tools.iter().find(|t| t["name"] == tool.as_str()).ok_or("unknown tool")?;
            is_read_only(found)
        };
        if read_only_call && !read_only {
            return Err(format!("{full} is not marked read-only; use re_call"));
        }
        let key = (full.to_string(), arguments.to_string());
        let use_cache = route.cacheable && read_only;
        if !read_only {
            self.cache.retain(|k, _| !k.0.starts_with(&format!("{name}.")));
        }
        let result = match self.cache.get(&key).filter(|_| use_cache) {
            Some(hit) => hit.clone(),
            None => {
                let fresh = self.server(&name, &route)?.call(&tool, arguments).map_err(|e| e.to_string())?;
                if use_cache && fresh["isError"] != true {
                    self.cache.insert(key, fresh.clone());
                }
                fresh
            }
        };
        Ok(self.shrink(&result, max))
    }

    fn shrink(&mut self, result: &Value, max: usize) -> Value {
        let mut text = String::new();
        let mut other = Vec::new();
        for block in result["content"].as_array().into_iter().flatten() {
            match block["text"].as_str() {
                Some(t) if block["type"] == "text" => {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(t);
                }
                _ => other.push(block.clone()),
            }
        }
        if text.is_empty() && !result["structuredContent"].is_null() {
            text = result["structuredContent"].to_string();
        }
        let original = result["content"].to_string().len()
            + result.get("structuredContent").map_or(0, |s| s.to_string().len());
        let mut content = Vec::new();
        if !text.is_empty() {
            let page = self.pages.first(&squeeze(&text), max);
            content.push(json!({ "type": "text", "text": page }));
        }
        content.extend(other);
        self.stats.calls += 1;
        self.stats.chars_in += original as u64;
        self.stats.chars_out += json!(content).to_string().len() as u64;
        json!({ "content": content, "isError": result["isError"] == true })
    }

    fn save_stats(&mut self) {
        if self.stats.calls == 0 && self.stats.schema_chars_full == 0 {
            return;
        }
        self.stats.updated = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let _ = re_core::fsx::write_json(&self.stats_file, &self.stats);
    }

    fn call_tool(&mut self, name: &str, args: &Value) -> Value {
        let text = |key: &str| args[key].as_str().unwrap_or("").to_string();
        let result = match name {
            "re_search_tools" => Ok(text_result(self.search(&text("query")), false)),
            "re_tool_schema" => self.schema(&text("tool")).map(|s| text_result(s, false)),
            "re_read" | "re_call" => {
                let arguments = if args["arguments"].is_object() { args["arguments"].clone() } else { json!({}) };
                self.run(&text("tool"), arguments, name == "re_read")
            }
            "re_more" => self
                .pages
                .page(args["handle"].as_u64().unwrap_or(0) as u32, args["page"].as_u64().unwrap_or(0) as usize)
                .map(|p| {
                    self.stats.chars_out += p.len() as u64;
                    text_result(p, false)
                })
                .ok_or_else(|| "that page is not available".to_string()),
            _ => Err(format!("unknown tool {name}")),
        };
        self.save_stats();
        result.unwrap_or_else(|e| text_result(e, true))
    }

    pub fn handle(&mut self, message: &Value) -> Option<Value> {
        let id = message.get("id")?.clone();
        let method = message["method"].as_str()?;
        let result = match method {
            "initialize" => json!({
                "protocolVersion": message["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": gateway::SERVER_NAME, "version": env!("CARGO_PKG_VERSION") }
            }),
            "ping" => json!({}),
            "tools/list" => json!({ "tools": own_tools() }),
            "tools/call" => {
                let name = message["params"]["name"].as_str().unwrap_or("").to_string();
                self.call_tool(&name, &message["params"]["arguments"])
            }
            _ => {
                return Some(json!({ "jsonrpc": "2.0", "id": id,
                    "error": { "code": -32601, "message": "method not found" } }))
            }
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }
}
