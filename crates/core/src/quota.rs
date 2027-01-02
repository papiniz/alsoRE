use crate::agents::AgentId;
use crate::{fsx, proc, Env};
use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const HOUR: i64 = 3600;
const WEEK: i64 = 7 * 24 * HOUR;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

impl Tokens {
    fn add(&mut self, other: &Tokens) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub label: String,
    pub used_percent: f64,
    pub resets_at: Option<i64>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AgentQuota {
    pub agent: AgentId,
    pub source: &'static str,
    pub observed_at: Option<i64>,
    pub windows: Vec<Window>,
    pub tokens_5h: Option<Tokens>,
    pub tokens_7d: Option<Tokens>,
    pub live_supported: bool,
    pub detected: bool,
    pub note: Option<String>,
}

impl AgentQuota {
    fn empty(agent: AgentId) -> Self {
        Self {
            agent,
            source: "none",
            observed_at: None,
            windows: Vec::new(),
            tokens_5h: None,
            tokens_7d: None,
            live_supported: !matches!(agent, AgentId::Opencode),
            detected: false,
            note: None,
        }
    }
}

fn num(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn time(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::String(s) => DateTime::parse_from_rfc3339(s).ok().map(|d| d.timestamp()),
        Value::Number(n) => n.as_i64().map(|n| if n > 100_000_000_000 { n / 1000 } else { n }),
        _ => None,
    }
}

fn window_label(seconds: i64) -> String {
    match seconds {
        s if s >= WEEK => "7d".into(),
        s if s >= 86_400 => format!("{}d", s / 86_400),
        s => format!("{}h", (s + HOUR / 2) / HOUR),
    }
}

pub fn claude_tokens<'a>(
    lines: impl Iterator<Item = &'a str>,
    now: i64,
    seen: &mut HashSet<String>,
    out: &mut AgentQuota,
) {
    for line in lines {
        if !line.contains("\"usage\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let (Some(usage), Some(at)) = (v.pointer("/message/usage"), time(v.get("timestamp"))) else {
            continue;
        };
        if now - at > WEEK {
            continue;
        }
        let id = format!(
            "{}:{}",
            v.pointer("/message/id").and_then(Value::as_str).unwrap_or(""),
            v.get("requestId").and_then(Value::as_str).unwrap_or("")
        );
        if id != ":" && !seen.insert(id) {
            continue;
        }
        let tokens = Tokens {
            input: num(usage, "input_tokens"),
            output: num(usage, "output_tokens"),
            cache_read: num(usage, "cache_read_input_tokens"),
            cache_write: num(usage, "cache_creation_input_tokens"),
        };
        out.tokens_7d.get_or_insert_default().add(&tokens);
        let five = out.tokens_5h.get_or_insert_default();
        if now - at <= 5 * HOUR {
            five.add(&tokens);
        }
        out.source = "local";
        out.observed_at = out.observed_at.max(Some(at));
    }
}

pub fn codex_limits(text: &str) -> Option<(i64, Vec<Window>)> {
    text.lines().rev().filter(|l| l.contains("\"rate_limits\"")).find_map(|line| {
        let v: Value = serde_json::from_str(line).ok()?;
        let limits = v.pointer("/payload/rate_limits")?;
        let at = time(v.get("timestamp"))?;
        let windows: Vec<Window> = ["primary", "secondary"]
            .iter()
            .filter_map(|key| {
                let w = limits.get(key)?;
                let used = w.get("used_percent")?.as_f64()?;
                let minutes = w.get("window_minutes").and_then(Value::as_i64).unwrap_or(0);
                let resets_at = time(w.get("resets_at")).or_else(|| {
                    w.get("resets_in_seconds").and_then(Value::as_i64).map(|s| at + s)
                });
                Some(Window { label: window_label(minutes * 60), used_percent: used, resets_at })
            })
            .collect();
        (!windows.is_empty()).then_some((at, windows))
    })
}

pub fn claude_history(v: &Value) -> Option<(i64, Vec<Window>)> {
    let sample = v.get("samples")?.as_array()?.iter().max_by_key(|s| s.get("t").and_then(Value::as_i64))?;
    let at = time(sample.get("t"))?;
    let usage = sample.get("u")?;
    let windows: Vec<Window> = [("fh", "5h"), ("sd", "7d")]
        .iter()
        .filter_map(|(key, label)| {
            Some(Window { label: (*label).into(), used_percent: usage.get(key)?.as_f64()?, resets_at: None })
        })
        .collect();
    (!windows.is_empty()).then_some((at, windows))
}

fn still_current(at: i64, windows: Vec<Window>, now: i64) -> Vec<Window> {
    windows
        .into_iter()
        .filter(|w| now - at < if w.label == "5h" { 5 * HOUR } else { WEEK })
        .collect()
}

fn claude_desktop(env: &Env, now: i64) -> Option<(i64, Vec<Window>)> {
    let (at, windows) = crate::agents::claude_desktop_dirs(env)
        .iter()
        .filter_map(|f| std::fs::read_to_string(f.join("plan-usage-history.json")).ok())
        .filter_map(|text| claude_history(&serde_json::from_str(&text).ok()?))
        .max_by_key(|(at, _)| *at)?;
    let windows = still_current(at, windows, now);
    (!windows.is_empty()).then_some((at, windows))
}

pub fn claude_live(v: &Value) -> Vec<Window> {
    [("five_hour", "5h"), ("seven_day", "7d"), ("seven_day_opus", "7d Opus"), ("seven_day_sonnet", "7d Sonnet")]
        .iter()
        .filter_map(|(key, label)| {
            let w = v.get(key)?;
            Some(Window {
                label: (*label).into(),
                used_percent: w.get("utilization")?.as_f64()?,
                resets_at: time(w.get("resets_at")),
            })
        })
        .collect()
}

pub fn codex_live(v: &Value) -> Vec<Window> {
    ["primary_window", "secondary_window"]
        .iter()
        .filter_map(|key| {
            let w = v.get("rate_limit")?.get(key)?;
            Some(Window {
                label: window_label(w.get("limit_window_seconds").and_then(Value::as_i64).unwrap_or(0)),
                used_percent: w.get("used_percent")?.as_f64()?,
                resets_at: time(w.get("reset_at")),
            })
        })
        .collect()
}

pub fn antigravity_live(v: &Value) -> Vec<Window> {
    let root = v.get("response").unwrap_or(v);
    let groups: Vec<&Value> = match root.get("groups").and_then(Value::as_array) {
        Some(g) => g.iter().collect(),
        None => vec![root],
    };
    let mut out = Vec::new();
    for group in groups {
        let name = group.get("displayName").and_then(Value::as_str);
        for bucket in group.get("buckets").and_then(Value::as_array).into_iter().flatten() {
            if bucket.get("disabled").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let Some(left) = bucket.get("remainingFraction").and_then(Value::as_f64) else { continue };
            let window = bucket.get("window").and_then(Value::as_str).map(|w| match w {
                "weekly" => "7d".to_string(),
                "daily" => "1d".to_string(),
                "five_hour" | "session" => "5h".to_string(),
                other => match other.trim_end_matches('s').parse::<i64>() {
                    Ok(seconds) => window_label(seconds),
                    Err(_) => other.to_string(),
                },
            });
            let window = window.or_else(|| bucket.get("displayName").and_then(Value::as_str).map(String::from));
            let label = [name.map(String::from), window].into_iter().flatten().collect::<Vec<_>>().join(", ");
            out.push(Window {
                label,
                used_percent: ((1.0 - left) * 100.0).clamp(0.0, 100.0),
                resets_at: time(bucket.get("resetTime")),
            });
        }
    }
    out
}

fn recent_files(dir: &Path, extension: &str, depth: u8, since: SystemTime, out: &mut Vec<(SystemTime, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            if depth > 0 {
                recent_files(&path, extension, depth - 1, since, out);
            }
        } else if path.extension().is_some_and(|e| e == extension) {
            if let Ok(modified) = meta.modified() {
                if modified >= since {
                    out.push((modified, path));
                }
            }
        }
    }
}

fn recent(dir: &Path, depth: u8) -> Vec<PathBuf> {
    let since = SystemTime::now() - Duration::from_secs(WEEK as u64 + 86_400);
    let mut files = Vec::new();
    recent_files(dir, "jsonl", depth, since, &mut files);
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.into_iter().map(|f| f.1).collect()
}

fn claude_local(env: &Env, now: i64, out: &mut AgentQuota) {
    let mut seen = HashSet::new();
    for file in recent(&env.home.join(".claude/projects"), 3) {
        if let Ok(text) = std::fs::read_to_string(file) {
            claude_tokens(text.lines(), now, &mut seen, out);
        }
    }
}

fn codex_local(env: &Env, now: i64, out: &mut AgentQuota) {
    for file in recent(&env.codex_home.join("sessions"), 4).into_iter().take(20) {
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        if let Some((at, mut windows)) = codex_limits(&text) {
            windows.retain(|w| w.resets_at.is_none_or(|r| r > now));
            out.source = "local";
            out.observed_at = Some(at);
            out.windows = windows;
            return;
        }
    }
}

fn opencode_local(env: &Env, now: i64, out: &mut AgentQuota) -> Result<()> {
    let db = env.home.join(".local/share/opencode/opencode.db");
    if !db.exists() {
        return Ok(());
    }
    let conn = rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(Duration::from_secs(2))?;
    let table: String = conn.query_row(
        "select name from sqlite_master where type='table' and name in ('session_message','message') order by name desc limit 1",
        [],
        |r| r.get(0),
    )?;
    let mut stmt = conn.prepare(&format!("select time_created, data from {table} where time_created > ?1"))?;
    let rows = stmt.query_map([(now - WEEK) * 1000], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (ms, data) = row?;
        let Ok(v) = serde_json::from_str::<Value>(&data) else { continue };
        let Some(t) = v.get("tokens") else { continue };
        let cache = t.get("cache").cloned().unwrap_or_default();
        let tokens = Tokens {
            input: num(t, "input"),
            output: num(t, "output") + num(t, "reasoning"),
            cache_read: num(&cache, "read"),
            cache_write: num(&cache, "write"),
        };
        let at = ms / 1000;
        out.tokens_7d.get_or_insert_default().add(&tokens);
        let five = out.tokens_5h.get_or_insert_default();
        if now - at <= 5 * HOUR {
            five.add(&tokens);
        }
        out.source = "local";
        out.observed_at = out.observed_at.max(Some(at));
    }
    Ok(())
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().timeout(Duration::from_secs(15)).build()?)
}

async fn json_of(response: reqwest::Response) -> Result<Value> {
    let status = response.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        bail!("sign-in-expired");
    }
    if !status.is_success() {
        bail!("http-{}", status.as_u16());
    }
    Ok(response.json().await?)
}

async fn claude_remote(env: &Env) -> Result<Vec<Window>> {
    let creds: Value = fsx::read_json(&env.home.join(".claude/.credentials.json"))?;
    let token = creds
        .pointer("/claudeAiOauth/accessToken")
        .and_then(Value::as_str)
        .context("not-signed-in")?;
    let response = client()?
        .get("https://api.anthropic.com/api/oauth/usage")
        .bearer_auth(token)
        .header("anthropic-beta", "oauth-2025-04-20")
        .send()
        .await?;
    Ok(claude_live(&json_of(response).await?))
}

async fn codex_remote(env: &Env) -> Result<Vec<Window>> {
    let auth: Value = fsx::read_json(&env.codex_home.join("auth.json"))?;
    let token = auth
        .pointer("/tokens/access_token")
        .and_then(Value::as_str)
        .context("not-signed-in")?;
    let mut request = client()?.get("https://chatgpt.com/backend-api/wham/usage").bearer_auth(token);
    if let Some(id) = auth.pointer("/tokens/account_id").and_then(Value::as_str) {
        request = request.header("chatgpt-account-id", id);
    }
    Ok(codex_live(&json_of(request.send().await?).await?))
}

struct LanguageServer {
    port: u16,
    token: String,
}

fn antigravity_servers(env: &Env) -> Vec<LanguageServer> {
    let mut files: Vec<(SystemTime, PathBuf)> = Vec::new();
    for app in ["antigravity", "antigravity-ide"] {
        recent_files(&env.home.join(".gemini").join(app).join("daemon"), "json", 0, SystemTime::UNIX_EPOCH, &mut files);
    }
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files
        .into_iter()
        .filter_map(|(_, path)| {
            let v: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
            Some(LanguageServer {
                port: u16::try_from(v.get("httpPort")?.as_u64()?).ok()?,
                token: v.get("csrfToken")?.as_str()?.to_string(),
            })
        })
        .take(8)
        .collect()
}

async fn antigravity_processes() -> Result<Vec<LanguageServer>> {
    let script = "Get-CimInstance Win32_Process -Filter \"Name LIKE 'agy%' OR Name LIKE 'language_server%'\" | ForEach-Object { \"$($_.ProcessId)`t$($_.CommandLine)\" }";
    let processes = proc::run("powershell", &["-NoProfile", "-NonInteractive", "-Command", script]).await?;
    let netstat = proc::run("netstat", &["-ano", "-p", "tcp"]).await?;
    let csrf = regex::Regex::new(r#"--csrf_token[=\s]+["']?([^\s"']+)"#)?;
    let mut out = Vec::new();
    for line in processes.stdout.lines() {
        let Some((pid, command)) = line.split_once('\t') else { continue };
        let Some(token) = csrf.captures(command).map(|c| c[1].to_string()) else { continue };
        for row in netstat.stdout.lines() {
            let cols: Vec<&str> = row.split_whitespace().collect();
            if cols.len() >= 5 && cols[3] == "LISTENING" && cols[4] == pid.trim() {
                if let Some(port) = cols[1].rsplit(':').next().and_then(|p| p.parse().ok()) {
                    out.push(LanguageServer { port, token: token.clone() });
                }
            }
        }
    }
    Ok(out)
}

async fn ask_language_server(http: &reqwest::Client, server: &LanguageServer) -> Option<Vec<Window>> {
    let url = format!(
        "http://127.0.0.1:{}/exa.language_server_pb.LanguageServerService/RetrieveUserQuotaSummary",
        server.port
    );
    let response = http
        .post(url)
        .header("Connect-Protocol-Version", "1")
        .header("X-Codeium-Csrf-Token", &server.token)
        .json(&serde_json::json!({ "forceRefresh": true }))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let windows = antigravity_live(&response.json().await.ok()?);
    (!windows.is_empty()).then_some(windows)
}

async fn antigravity_remote(env: &Env) -> Result<Vec<Window>> {
    let http = reqwest::Client::builder().timeout(Duration::from_secs(8)).no_proxy().build()?;
    for server in antigravity_servers(env) {
        if let Some(windows) = ask_language_server(&http, &server).await {
            return Ok(windows);
        }
    }
    for server in antigravity_processes().await? {
        if let Some(windows) = ask_language_server(&http, &server).await {
            return Ok(windows);
        }
    }
    bail!("antigravity-not-running")
}

pub fn local(env: &Env, agent: AgentId) -> AgentQuota {
    let mut out = AgentQuota::empty(agent);
    out.detected = agent.detect(env) || (agent == AgentId::Antigravity && AgentId::AntigravityIde.detect(env));
    let now = Utc::now().timestamp();
    match agent {
        AgentId::ClaudeCode => {
            claude_local(env, now, &mut out);
            if let Some((at, windows)) = claude_desktop(env, now) {
                out.source = "local";
                out.observed_at = Some(at);
                out.windows = windows;
            }
        }
        AgentId::Codex => codex_local(env, now, &mut out),
        AgentId::Opencode => {
            if opencode_local(env, now, &mut out).is_err() {
                out.note = Some("unreadable".into());
            }
        }
        AgentId::Antigravity | AgentId::AntigravityIde => {}
        AgentId::Freepi | AgentId::FreepiDesktop => {}
    }
    out
}

pub async fn add_live(env: &Env, quota: &mut AgentQuota) {
    let result = match quota.agent {
        AgentId::ClaudeCode => claude_remote(env).await,
        AgentId::Codex => codex_remote(env).await,
        AgentId::Antigravity | AgentId::AntigravityIde => antigravity_remote(env).await,
        AgentId::Opencode | AgentId::Freepi | AgentId::FreepiDesktop => return,
    };
    match result {
        Ok(windows) if !windows.is_empty() => {
            quota.source = "live";
            quota.observed_at = Some(Utc::now().timestamp());
            quota.windows = windows;
        }
        Ok(_) => quota.note = Some("no-data".into()),
        Err(e) => {
            let code = e.to_string();
            let short = !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            let code = if short { code } else { "request-failed".into() };
            if !(code == "not-signed-in" && !quota.windows.is_empty()) {
                quota.note = Some(code);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_usage_counts_each_message_once_and_splits_windows() {
        let now = 1_800_000_000;
        let line = |at: i64, id: &str| {
            format!(
                r#"{{"timestamp":"{}","requestId":"r","message":{{"id":"{id}","usage":{{"input_tokens":10,"output_tokens":1}}}}}}"#,
                DateTime::from_timestamp(at, 0).unwrap().to_rfc3339()
            )
        };
        let text = [line(now - 60, "a"), line(now - 60, "a"), line(now - 6 * HOUR, "b"), line(now - 8 * 86_400, "c")]
            .join("\n");
        let mut out = AgentQuota::empty(AgentId::ClaudeCode);
        claude_tokens(text.lines(), now, &mut HashSet::new(), &mut out);
        assert_eq!(out.tokens_5h.unwrap().input, 10);
        assert_eq!(out.tokens_7d.unwrap().input, 20);
    }

    #[test]
    fn codex_takes_the_newest_snapshot() {
        let text = concat!(
            r#"{"timestamp":"2027-01-01T10:00:00Z","payload":{"rate_limits":{"primary":{"used_percent":5,"window_minutes":300,"resets_at":1}}}}"#,
            "\n",
            r#"{"timestamp":"2027-01-01T11:00:00Z","payload":{"rate_limits":{"primary":{"used_percent":40,"window_minutes":300,"resets_in_seconds":60},"secondary":{"used_percent":7,"window_minutes":10080}}}}"#
        );
        let (at, windows) = codex_limits(text).unwrap();
        assert_eq!(windows[0], Window { label: "5h".into(), used_percent: 40.0, resets_at: Some(at + 60) });
        assert_eq!(windows[1].label, "7d");
    }

    #[test]
    fn desktop_history_takes_the_newest_sample() {
        let v = serde_json::json!({"version":2,"samples":[{"t":1000000000000i64,"u":{"fh":9,"sd":9}},{"t":1798742437347i64,"u":{"fh":12,"sd":22}}]});
        let (at, windows) = claude_history(&v).unwrap();
        assert_eq!((at, windows[0].used_percent, windows[1].label.as_str()), (1798742437, 12.0, "7d"));
        let later = still_current(at, windows, at + 6 * HOUR);
        assert_eq!(later.iter().map(|w| w.label.as_str()).collect::<Vec<_>>(), ["7d"]);
        let weekly = serde_json::json!({"response":{"groups":[{"displayName":"Gemini Models","buckets":[{"window":"weekly","remainingFraction":0.5}]}]}});
        assert_eq!(antigravity_live(&weekly)[0].label, "Gemini Models, 7d");
    }

    #[test]
    fn live_responses_are_parsed() {
        let claude = serde_json::json!({"five_hour":{"utilization":12.5,"resets_at":"2027-01-01T00:00:00Z"},"seven_day":null});
        assert_eq!(claude_live(&claude).len(), 1);
        let codex = serde_json::json!({"rate_limit":{"primary_window":{"used_percent":3,"limit_window_seconds":18000,"reset_at":1800000000}}});
        assert_eq!(codex_live(&codex)[0].label, "5h");
        let agy = serde_json::json!({"response":{"groups":[{"displayName":"Gemini","buckets":[{"window":"604800s","remainingFraction":0.75},{"disabled":true,"remainingFraction":0.1}]}]}});
        let w = antigravity_live(&agy);
        assert_eq!((w.len(), w[0].used_percent, w[0].label.as_str()), (1, 25.0, "Gemini, 7d"));
    }
}
