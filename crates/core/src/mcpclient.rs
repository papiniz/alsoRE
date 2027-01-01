use anyhow::{bail, Context, Result};
use crate::mcpcfg::McpSpec;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const START_TIMEOUT: Duration = Duration::from_secs(120);
const CALL_TIMEOUT: Duration = Duration::from_secs(180);

pub struct Downstream {
    child: Child,
    stdin: ChildStdin,
    incoming: Receiver<Value>,
    next_id: u64,
    pub tools: Vec<Value>,
    errors: Arc<Mutex<VecDeque<String>>>,
}

impl Downstream {
    pub fn start(spec: &McpSpec) -> Result<Self> {
        Self::start_within(spec, START_TIMEOUT)
    }

    pub fn start_within(spec: &McpSpec, timeout: Duration) -> Result<Self> {
        let program = crate::proc::which(&spec.command).unwrap_or_else(|| spec.command.clone().into());
        let mut command = Command::new(program);
        command
            .args(&spec.args)
            .envs(&spec.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, crate::proc::CREATE_NO_WINDOW);
        let mut child = command.spawn().with_context(|| format!("cannot start {}", spec.command))?;
        let stdin = child.stdin.take().context("no stdin")?;
        let stdout = child.stdout.take().context("no stdout")?;
        let errors: Arc<Mutex<VecDeque<String>>> = Default::default();
        let stderr = child.stderr.take().context("no stderr")?;
        let sink = errors.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut kept = sink.lock().unwrap_or_else(|e| e.into_inner());
                kept.push_back(line.chars().take(300).collect());
                if kept.len() > 12 {
                    kept.pop_front();
                }
            }
        });
        let (tx, incoming) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Ok(value) = serde_json::from_str::<Value>(&line) {
                    if tx.send(value).is_err() {
                        break;
                    }
                }
            }
        });
        let mut me = Self { child, stdin, incoming, next_id: 0, tools: Vec::new(), errors };
        if let Err(e) = me.handshake(timeout) {
            std::thread::sleep(Duration::from_millis(300));
            let log: Vec<String> = me.errors.lock().unwrap_or_else(|p| p.into_inner()).iter().cloned().collect();
            bail!("{e}{}{}", if log.is_empty() { "" } else { "\n" }, log.join("\n"));
        }
        Ok(me)
    }

    fn handshake(&mut self, timeout: Duration) -> Result<()> {
        self.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "re-gateway", "version": env!("CARGO_PKG_VERSION") }
            }),
            timeout,
        )?;
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        let mut cursor: Option<String> = None;
        loop {
            let params = cursor.as_ref().map_or(json!({}), |c| json!({ "cursor": c }));
            let result = self.request("tools/list", params, timeout)?;
            self.tools.extend(result["tools"].as_array().cloned().unwrap_or_default());
            cursor = result["nextCursor"].as_str().map(String::from);
            if cursor.is_none() || self.tools.len() > 2000 {
                break;
            }
        }
        Ok(())
    }

    fn send(&mut self, message: &Value) -> Result<()> {
        writeln!(self.stdin, "{message}")?;
        self.stdin.flush()?;
        Ok(())
    }

    fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let message = match self.incoming.recv_timeout(left) {
                Ok(m) => m,
                Err(RecvTimeoutError::Timeout) => bail!("the server did not answer in time"),
                Err(RecvTimeoutError::Disconnected) => bail!("the server stopped"),
            };
            if message.get("method").is_some() {
                if let Some(request_id) = message.get("id") {
                    let reply = if message["method"] == "ping" {
                        json!({ "jsonrpc": "2.0", "id": request_id, "result": {} })
                    } else {
                        json!({ "jsonrpc": "2.0", "id": request_id,
                                "error": { "code": -32601, "message": "not supported by the gateway" } })
                    };
                    self.send(&reply)?;
                }
                continue;
            }
            if message["id"].as_u64() != Some(id) {
                continue;
            }
            if let Some(error) = message.get("error") {
                bail!("{}", error["message"].as_str().unwrap_or("server error"));
            }
            return Ok(message["result"].clone());
        }
    }

    pub fn call(&mut self, tool: &str, arguments: Value) -> Result<Value> {
        self.request("tools/call", json!({ "name": tool, "arguments": arguments }), CALL_TIMEOUT)
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Downstream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
