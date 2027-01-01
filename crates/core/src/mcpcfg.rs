use anyhow::{bail, Context, Result};
use jsonc_parser::cst::{CstInputValue, CstObject, CstRootNode};
use jsonc_parser::ParseOptions;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use toml_edit::{Array, DocumentMut, Item, Table};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct McpSpec {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    McpServers,
    CodexToml,
    OpenCode,
}

fn parse_root(text: &str) -> Result<CstRootNode> {
    let text = if text.trim().is_empty() { "{}\n" } else { text };
    CstRootNode::parse(text, &ParseOptions::default()).context("config file is not valid JSON")
}

fn child_object(parent: &CstObject, name: &str) -> Result<CstObject> {
    if parent.get(name).is_some() && parent.object_value(name).is_none() {
        bail!("\"{name}\" in the config file is not an object");
    }
    Ok(parent.object_value_or_set(name))
}

fn root_object(root: &CstRootNode) -> Result<CstObject> {
    if root.value().is_some() && root.object_value().is_none() {
        bail!("config file root is not an object");
    }
    Ok(root.object_value_or_set())
}

fn opencode_is_v1(root: &CstObject) -> bool {
    let Some(mcp) = root.object_value("mcp") else {
        return false;
    };
    if mcp.get("servers").is_some() {
        return false;
    }
    !mcp.properties().is_empty()
}

fn servers_object(root: &CstRootNode, format: Format) -> Result<(CstObject, bool)> {
    let obj = root_object(root)?;
    match format {
        Format::McpServers => Ok((child_object(&obj, "mcpServers")?, false)),
        Format::OpenCode => {
            let v1 = opencode_is_v1(&obj);
            let mcp = child_object(&obj, "mcp")?;
            if v1 {
                Ok((mcp, true))
            } else {
                Ok((child_object(&mcp, "servers")?, false))
            }
        }
        Format::CodexToml => bail!("not a JSON format"),
    }
}

fn to_cst(value: &Value) -> CstInputValue {
    match value {
        Value::Null => CstInputValue::Null,
        Value::Bool(b) => CstInputValue::Bool(*b),
        Value::Number(n) => CstInputValue::Number(n.to_string()),
        Value::String(s) => CstInputValue::String(s.clone()),
        Value::Array(a) => CstInputValue::Array(a.iter().map(to_cst).collect()),
        Value::Object(o) => CstInputValue::Object(o.iter().map(|(k, v)| (k.clone(), to_cst(v))).collect()),
    }
}

fn entry(format: Format, v1: bool, spec: &McpSpec) -> Value {
    let mut out = Map::new();
    match format {
        Format::OpenCode => {
            let mut command = vec![spec.command.clone()];
            command.extend(spec.args.iter().cloned());
            out.insert("type".into(), json!("local"));
            out.insert("command".into(), json!(command));
            if !spec.env.is_empty() {
                out.insert("environment".into(), json!(spec.env));
            }
            if v1 {
                out.insert("enabled".into(), json!(true));
            }
        }
        _ => {
            out.insert("command".into(), json!(spec.command));
            out.insert("args".into(), json!(spec.args));
            if !spec.env.is_empty() {
                out.insert("env".into(), json!(spec.env));
            }
        }
    }
    Value::Object(out)
}

fn toml_doc(text: &str) -> Result<DocumentMut> {
    text.parse::<DocumentMut>().context("config.toml is not valid TOML")
}

pub fn set_server(format: Format, text: Option<&str>, name: &str, spec: &McpSpec) -> Result<String> {
    let text = text.unwrap_or("").trim_start_matches('\u{feff}');
    if format == Format::CodexToml {
        let mut doc = toml_doc(text)?;
        let servers = doc.entry("mcp_servers").or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        });
        let servers = servers.as_table_like_mut().context("mcp_servers is not a table")?;
        let mut table = Table::new();
        table.insert("command", toml_edit::value(spec.command.as_str()));
        let args: Array = spec.args.iter().map(String::as_str).collect();
        table.insert("args", toml_edit::value(args));
        if !spec.env.is_empty() {
            let mut env = Table::new();
            for (k, v) in &spec.env {
                env.insert(k, toml_edit::value(v.as_str()));
            }
            table.insert("env", Item::Table(env));
        }
        servers.insert(name, Item::Table(table));
        return Ok(doc.to_string());
    }
    let root = parse_root(text)?;
    let (servers, v1) = servers_object(&root, format)?;
    let value = to_cst(&entry(format, v1, spec));
    match servers.get(name) {
        Some(prop) => prop.set_value(value),
        None => {
            servers.append(name, value);
        }
    }
    Ok(root.to_string())
}

pub fn remove_server(format: Format, text: &str, name: &str) -> Result<Option<String>> {
    let text = text.trim_start_matches('\u{feff}');
    if get_server(format, text, name)?.is_none() {
        return Ok(None);
    }
    if format == Format::CodexToml {
        let mut doc = toml_doc(text)?;
        if let Some(servers) = doc.get_mut("mcp_servers").and_then(Item::as_table_like_mut) {
            servers.remove(name);
        }
        return Ok(Some(doc.to_string()));
    }
    let root = parse_root(text)?;
    let (servers, _) = servers_object(&root, format)?;
    if let Some(prop) = servers.get(name) {
        prop.remove();
    }
    Ok(Some(root.to_string()))
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

fn string_map(value: Option<&Value>) -> BTreeMap<String, String> {
    value
        .and_then(Value::as_object)
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

pub fn servers(format: Format, text: &str) -> Result<BTreeMap<String, McpSpec>> {
    let text = text.trim_start_matches('\u{feff}');
    let mut out = BTreeMap::new();
    if text.trim().is_empty() {
        return Ok(out);
    }
    let value: Value = if format == Format::CodexToml {
        let doc = toml_doc(text)?;
        let Some(table) = doc.get("mcp_servers").and_then(Item::as_table_like) else {
            return Ok(out);
        };
        for (name, item) in table.iter() {
            let Some(t) = item.as_table_like() else { continue };
            let command = t.get("command").and_then(Item::as_str).unwrap_or("").to_string();
            let args = t
                .get("args")
                .and_then(Item::as_array)
                .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default();
            let env = t
                .get("env")
                .and_then(Item::as_table_like)
                .map(|e| {
                    e.iter()
                        .filter_map(|(k, v)| v.as_str().map(|v| (k.to_string(), v.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            out.insert(name.to_string(), McpSpec { command, args, env });
        }
        return Ok(out);
    } else {
        jsonc_parser::parse_to_serde_value(text, &ParseOptions::default())
            .context("config file is not valid JSON")?
    };
    let map = match format {
        Format::McpServers => value.get("mcpServers"),
        _ => value.get("mcp").map(|m| m.get("servers").unwrap_or(m)),
    };
    let Some(map) = map.and_then(Value::as_object) else {
        return Ok(out);
    };
    for (name, item) in map {
        let spec = if format == Format::OpenCode {
            let mut command = strings(item.get("command"));
            let program = if command.is_empty() { String::new() } else { command.remove(0) };
            McpSpec { command: program, args: command, env: string_map(item.get("environment")) }
        } else {
            McpSpec {
                command: item.get("command").and_then(Value::as_str).unwrap_or("").to_string(),
                args: strings(item.get("args")),
                env: string_map(item.get("env")),
            }
        };
        out.insert(name.clone(), spec);
    }
    Ok(out)
}

pub fn get_server(format: Format, text: &str, name: &str) -> Result<Option<McpSpec>> {
    Ok(servers(format, text)?.remove(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> McpSpec {
        McpSpec {
            command: "uvx".into(),
            args: vec!["tool".into(), "--stdio".into()],
            env: BTreeMap::from([("A".into(), "1".into())]),
        }
    }

    fn round_trip(format: Format, before: &str, keep: &[&str]) -> String {
        let after = set_server(format, Some(before), "mine", &spec()).unwrap();
        for k in keep {
            assert!(after.contains(k), "lost {k:?} in:\n{after}");
        }
        assert_eq!(get_server(format, &after, "mine").unwrap().unwrap(), spec());
        let removed = remove_server(format, &after, "mine").unwrap().unwrap();
        assert!(get_server(format, &removed, "mine").unwrap().is_none());
        for k in keep {
            assert!(removed.contains(k), "lost {k:?} in:\n{removed}");
        }
        after
    }

    #[test]
    fn json_keeps_comments_and_other_keys() {
        let before = "{\n  // keep me\n  \"theme\": \"x\",\n  \"mcpServers\": { \"other\": { \"command\": \"a\" } }\n}\n";
        round_trip(Format::McpServers, before, &["// keep me", "\"theme\"", "\"other\""]);
    }

    #[test]
    fn json_from_nothing() {
        let after = set_server(Format::McpServers, None, "mine", &spec()).unwrap();
        assert_eq!(get_server(Format::McpServers, &after, "mine").unwrap().unwrap(), spec());
    }

    #[test]
    fn toml_keeps_comments_and_tables() {
        let before = "# keep me\nmodel = \"m\"\n\n[mcp_servers.other]\ncommand = \"a\"\n";
        round_trip(Format::CodexToml, before, &["# keep me", "model = \"m\"", "[mcp_servers.other]"]);
    }

    #[test]
    fn opencode_follows_existing_layout() {
        let v1 = "{ \"mcp\": { \"unity\": { \"type\": \"remote\", \"url\": \"u\" } } }";
        let after = round_trip(Format::OpenCode, v1, &["unity"]);
        assert!(!after.contains("\"servers\""));
        let v2 = set_server(Format::OpenCode, None, "mine", &spec()).unwrap();
        assert!(v2.contains("\"servers\""));
    }

    #[test]
    fn refuses_to_clobber_wrong_types() {
        assert!(set_server(Format::McpServers, Some("{\"mcpServers\": 3}"), "m", &spec()).is_err());
        assert!(set_server(Format::McpServers, Some("[1]"), "m", &spec()).is_err());
    }

    #[test]
    fn removing_a_missing_server_changes_nothing() {
        assert!(remove_server(Format::McpServers, "{}", "nope").unwrap().is_none());
    }
}
