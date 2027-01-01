use crate::catalog::{McpItem, Text};
use anyhow::Result;
use serde_json::Value;

const URL: &str = "https://registry.modelcontextprotocol.io/v0.1/servers";

fn plain(text: &str, extra: &str) -> bool {
    !text.is_empty() && text.len() <= 200 && text.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

fn pool_id(name: &str) -> String {
    let tail = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();
    let id: String = tail.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    id.trim_matches('-').chars().take(48).collect()
}

fn fixed_args(list: Option<&Value>) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for arg in list.and_then(Value::as_array).into_iter().flatten() {
        let value = arg["value"].as_str().or_else(|| arg["default"].as_str());
        let Some(value) = value else {
            if arg["isRequired"] == true {
                return None;
            }
            continue;
        };
        if !plain(value, "_-./:=@,") {
            return None;
        }
        if arg["type"] == "named" {
            let name = arg["name"].as_str()?;
            if !plain(name, "_-") {
                return None;
            }
            out.push(name.to_string());
        }
        out.push(value.to_string());
    }
    Some(out)
}

fn from_package(package: &Value) -> Option<(String, Vec<String>, String)> {
    let kind = package["registryType"].as_str()?;
    let id = package["identifier"].as_str()?;
    let version = package["version"].as_str().unwrap_or("latest");
    if package["transport"]["type"] != "stdio" || !plain(id, "_-./@:") || !plain(version, "._-+") {
        return None;
    }
    let runtime = fixed_args(package.get("runtimeArguments"))?;
    let extra = fixed_args(package.get("packageArguments"))?;
    let (command, mut args) = match kind {
        "npm" => ("cmd", vec!["/c".into(), "npx".into(), "-y".into(), format!("{id}@{version}")]),
        "pypi" => ("uvx", vec![format!("{id}=={version}")]),
        "oci" => {
            let mut run = vec!["run".into(), "-i".into(), "--rm".into()];
            run.extend(runtime);
            for env in package["environmentVariables"].as_array().into_iter().flatten() {
                let name = env["name"].as_str().filter(|n| plain(n, "_"))?;
                run.extend(["-e".into(), name.to_string()]);
            }
            run.push(id.to_string());
            ("docker", run)
        }
        _ => return None,
    };
    args.extend(extra);
    Some((command.into(), args, version.to_string()))
}

pub fn parse(response: &Value) -> Vec<McpItem> {
    let mut out: Vec<McpItem> = Vec::new();
    for entry in response["servers"].as_array().into_iter().flatten() {
        let server = &entry["server"];
        let Some(name) = server["name"].as_str() else { continue };
        let id = pool_id(name);
        if id.is_empty() || out.iter().any(|o| o.id == id) {
            continue;
        }
        let description = server["description"].as_str().unwrap_or("").chars().take(240).collect::<String>();
        let homepage = server["repository"]["url"]
            .as_str()
            .or_else(|| server["websiteUrl"].as_str())
            .filter(|u| u.starts_with("https://"))
            .unwrap_or("https://registry.modelcontextprotocol.io")
            .to_string();
        let mut item = McpItem {
            id,
            name: server["title"].as_str().unwrap_or(name).chars().take(80).collect(),
            description: Text::from([("en".into(), description)]),
            homepage,
            license: String::new(),
            version: server["version"].as_str().unwrap_or("").to_string(),
            command: String::new(),
            args: Vec::new(),
            env: Default::default(),
            requires: Vec::new(),
            cacheable: false,
            custom: false,
            category: "registry".into(),
            manual: true,
            ask: Vec::new(),
        };
        let runnable = server["packages"].as_array().into_iter().flatten().find_map(|p| {
            let (command, args, version) = from_package(p)?;
            Some((p, command, args, version))
        });
        if let Some((package, command, args, version)) = runnable {
            item.manual = false;
            item.requires = vec![match command.as_str() {
                "cmd" => "Node.js".into(),
                "uvx" => "uv".into(),
                _ => "Docker".into(),
            }];
            item.command = command;
            item.args = args;
            item.version = version;
            for env in package["environmentVariables"].as_array().into_iter().flatten() {
                let Some(key) = env["name"].as_str().filter(|n| plain(n, "_")) else { continue };
                if env["isRequired"] == true {
                    let key = key.to_ascii_uppercase();
                    item.env.insert(key.clone(), format!("{{{key}}}"));
                    item.ask.push(key);
                }
            }
        }
        out.push(item);
    }
    out
}

pub async fn search(query: &str) -> Result<Vec<McpItem>> {
    let response: Value = reqwest::Client::builder()
        .user_agent("alsoRE")
        .timeout(std::time::Duration::from_secs(20))
        .build()?
        .get(URL)
        .query(&[("search", query.trim()), ("limit", "80"), ("version", "latest")])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(parse(&response))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_safe_commands_and_refuses_odd_ones() {
        let response = serde_json::json!({"servers":[
            {"server":{"name":"io.x/good","version":"1.0.0","packages":[{"registryType":"npm","identifier":"@x/good","version":"1.0.0","transport":{"type":"stdio"},"environmentVariables":[{"name":"KEY","isRequired":true}]}]}},
            {"server":{"name":"io.x/evil","packages":[{"registryType":"npm","identifier":"a&calc","version":"1","transport":{"type":"stdio"}}]}},
            {"server":{"name":"io.x/web","remotes":[{"type":"streamable-http","url":"https://e.example"}]}}
        ]});
        let items = parse(&response);
        assert_eq!(items[0].args, ["/c", "npx", "-y", "@x/good@1.0.0"]);
        assert_eq!(items[0].ask, ["KEY"]);
        assert!(!items[0].manual && items[1].manual && items[2].manual);
        assert!(items[1].command.is_empty());
    }
}
