use crate::mcpclient::Downstream;
use crate::{catalog, installer, ops, proc, store, toolplugins, Env};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Debug)]
pub struct Health {
    pub ok: bool,
    pub tools: Vec<String>,
    pub code: Option<&'static str>,
    pub detail: String,
    pub seconds: u64,
}

fn problem(code: &'static str, detail: impl Into<String>) -> Health {
    Health { ok: false, tools: Vec::new(), code: Some(code), detail: detail.into(), seconds: 0 }
}

pub fn test_server(env: &Env, id: &str, values: &BTreeMap<String, String>) -> Result<Health> {
    let item = catalog::mcp(env)?.into_iter().find(|m| m.id == id).context("unknown server")?;
    if item.manual {
        return Ok(problem("manual", item.homepage));
    }
    let mut all = ops::placeholders(env);
    all.extend(values.iter().filter(|(k, v)| item.ask.contains(k) && !v.is_empty()).map(|(k, v)| (k.clone(), v.clone())));
    let spec = match item.resolve(&all) {
        Ok(spec) => spec,
        Err(e) => {
            let text = e.to_string();
            return Ok(problem("missing-value", text.strip_prefix("missing:").unwrap_or(&text)));
        }
    };
    let program = match spec.args.first() {
        Some(flag) if spec.command == "cmd" && flag == "/c" => spec.args.get(1).cloned().unwrap_or_default(),
        _ => spec.command.clone(),
    };
    if proc::which(&program).is_none() && !std::path::Path::new(&program).is_file() {
        return Ok(problem("missing-program", program));
    }
    let started = Instant::now();
    let mut health = match Downstream::start_within(&spec, Duration::from_secs(90)) {
        Ok(server) => Health {
            ok: true,
            tools: server.tools.iter().filter_map(|t| t["name"].as_str().map(String::from)).collect(),
            code: None,
            detail: String::new(),
            seconds: 0,
        },
        Err(e) => problem("failed", format!("{e:#}")),
    };
    health.seconds = started.elapsed().as_secs();
    Ok(health)
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Update {
    pub kind: String,
    pub id: String,
    pub name: String,
    pub current: String,
    pub latest: String,
}

pub fn is_newer(current: &str, latest: &str) -> bool {
    let parts = |v: &str| -> Vec<(u64, String)> {
        v.trim_start_matches(['v', 'V'])
            .split(['.', '-', '_', '+', ' '])
            .map(|p| (p.parse().unwrap_or(0), p.to_string()))
            .collect()
    };
    let (a, b) = (parts(current), parts(latest));
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).map_or(0, |p| p.0);
        let y = b.get(i).map_or(0, |p| p.0);
        if x != y {
            return y > x;
        }
    }
    false
}

pub fn parse_versions(export: &Value) -> BTreeMap<String, String> {
    export["Sources"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|s| s["Packages"].as_array().into_iter().flatten())
        .filter_map(|p| Some((p["PackageIdentifier"].as_str()?.to_string(), p["Version"].as_str()?.to_string())))
        .collect()
}

pub async fn app_updates(env: &Env) -> Result<Vec<Update>> {
    std::fs::create_dir_all(&env.data)?;
    let file = env.data.join("winget-versions.json");
    let _ = std::fs::remove_file(&file);
    let path = file.to_string_lossy().into_owned();
    proc::run("winget", &["export", "-o", &path, "--include-versions", "--source", "winget", "--disable-interactivity"]).await?;
    let text = std::fs::read_to_string(&file).context("winget could not list installed packages")?;
    let installed = parse_versions(&serde_json::from_str(text.trim_start_matches('\u{feff}'))?);
    let index = store::index_path().await.context("the winget index was not found")?;
    let mut out = Vec::new();
    for (id, current) in installed {
        if !current.starts_with(|c: char| c.is_ascii_digit() || c == 'v') {
            continue;
        }
        let Some(package) = store::find_in_index(&index, &id)? else { continue };
        if is_newer(&current, &package.version) {
            out.push(Update { kind: "app".into(), id, name: package.name, current, latest: package.version });
        }
    }
    Ok(out)
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().user_agent("alsoRE").timeout(Duration::from_secs(20)).build()?)
}

pub async fn plugin_updates(env: &Env) -> Result<Vec<Update>> {
    let catalog = toolplugins::catalog()?;
    let http = client()?;
    let mut out = Vec::new();
    for (id, record) in toolplugins::installed(env)? {
        let Some(plugin) = catalog.iter().find(|p| p.id == id) else { continue };
        let latest = match plugin.mode.as_str() {
            "asset" => {
                let url = format!("https://api.github.com/repos/{}/releases/latest", plugin.repo);
                let Ok(response) = http.get(url).send().await else { continue };
                let Ok(release) = response.json::<Value>().await else { continue };
                release["tag_name"].as_str().map(String::from)
            }
            "archive" | "binja" => plugin.version.clone().filter(|v| !v.is_empty()),
            "source" | "imhex" => plugin.commit.as_ref().map(|c| c.chars().take(7).collect()),
            _ => None,
        };
        let Some(latest) = latest else { continue };
        let changed = match plugin.mode.as_str() {
            "source" => latest != record.version,
            "imhex" => false,
            _ => record.version != "latest" && is_newer(&record.version, &latest),
        };
        if changed {
            out.push(Update { kind: "plugin".into(), id, name: plugin.name.clone(), current: record.version, latest });
        }
    }
    Ok(out)
}

pub fn package_of(args: &[String]) -> Option<(&'static str, String, String)> {
    let position = args.iter().position(|a| a == "npx");
    if let Some(at) = position {
        let spec = args[at + 1..].iter().find(|a| !a.starts_with('-'))?;
        let split = spec.rfind('@').filter(|&i| i > 0)?;
        return Some(("npm", spec[..split].to_string(), spec[split + 1..].to_string()));
    }
    let spec = args.iter().find(|a| a.contains("=="))?;
    let (name, version) = spec.split_once("==")?;
    Some(("pypi", name.to_string(), version.to_string()))
}

async fn latest_package(http: &reqwest::Client, registry: &str, name: &str) -> Option<String> {
    let url = if registry == "npm" {
        format!("https://registry.npmjs.org/{}/latest", name.replace('/', "%2F"))
    } else {
        format!("https://pypi.org/pypi/{name}/json")
    };
    let value: Value = http.get(url).send().await.ok()?.json().await.ok()?;
    let version = if registry == "npm" { &value["version"] } else { &value["info"]["version"] };
    version.as_str().map(String::from)
}

pub async fn mcp_updates(env: &Env) -> Result<Vec<Update>> {
    let manifest = installer::manifest(env)?;
    let http = client()?;
    let mut out = Vec::new();
    for item in catalog::mcp(env)? {
        if ops::installed_for(&manifest, "mcp", &item.id).0.is_empty() {
            continue;
        }
        let Some((registry, name, current)) = package_of(&item.args) else { continue };
        if let Some(latest) = latest_package(&http, registry, &name).await {
            if is_newer(&current, &latest) {
                out.push(Update { kind: "mcp".into(), id: item.id, name: item.name, current, latest });
            }
        }
    }
    Ok(out)
}

pub async fn update_server(env: &Env, id: &str, latest: &str) -> Result<()> {
    let safe = !latest.is_empty() && latest.chars().all(|c| c.is_ascii_alphanumeric() || "._-+".contains(c));
    if !safe {
        bail!("unexpected version text");
    }
    let mut item = catalog::mcp(env)?.into_iter().find(|m| m.id == id).context("unknown server")?;
    let (registry, name, current) = package_of(&item.args).context("this server has no package version")?;
    let (from, to) = if registry == "npm" {
        (format!("{name}@{current}"), format!("{name}@{latest}"))
    } else {
        (format!("{name}=={current}"), format!("{name}=={latest}"))
    };
    for arg in &mut item.args {
        if *arg == from {
            *arg = to.clone();
        }
    }
    item.version = latest.to_string();
    catalog::save_override(env, &item)?;
    let manifest = installer::manifest(env)?;
    let (agents, through_gateway) = ops::installed_for(&manifest, "mcp", id);
    if !item.ask.is_empty() {
        bail!("reinstall this server from the pool: it needs the values you typed");
    }
    for outcome in ops::pool_install(env, "mcp", id, &agents, through_gateway, &BTreeMap::new()).await? {
        if let Some(error) = outcome.error {
            bail!(error);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_as_numbers() {
        assert!(is_newer("1.9.0", "1.10.0"));
        assert!(is_newer("v2.3", "2.3.1"));
        assert!(!is_newer("2.0.0", "2.0.0") && !is_newer("10.0", "9.9"));
    }

    #[test]
    fn reads_package_versions_from_commands() {
        let npx = ["/c", "npx", "-y", "@scope/pkg@1.2.3"].map(String::from);
        assert_eq!(package_of(&npx), Some(("npm", "@scope/pkg".into(), "1.2.3".into())));
        let uvx = ["tool==0.4"].map(String::from);
        assert_eq!(package_of(&uvx), Some(("pypi", "tool".into(), "0.4".into())));
        assert_eq!(package_of(&["run".to_string()]), None);
        let export = serde_json::json!({"Sources":[{"Packages":[{"PackageIdentifier":"a.b","Version":"1"}]}]});
        assert_eq!(parse_versions(&export)["a.b"], "1");
    }

    #[test]
    fn a_missing_program_is_reported_without_running_anything() {
        let env = crate::paths::temp_env("health");
        let item: catalog::McpItem =
            serde_json::from_str(r#"{"id":"none","name":"N","command":"no-such-program-here"}"#).unwrap();
        catalog::add_custom_mcp(&env, item).unwrap();
        let health = test_server(&env, "none", &BTreeMap::new()).unwrap();
        assert_eq!((health.ok, health.code), (false, Some("missing-program")));
    }
}
