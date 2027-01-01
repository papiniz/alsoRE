use anyhow::{bail, Context, Result};
use re_core::agents::AgentId;
use re_core::settings::Settings;
use re_core::{gateway, memory, ops, store, Env};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn text<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args[key].as_str().with_context(|| format!("missing {key}"))
}

fn agent(args: &Value) -> Result<AgentId> {
    AgentId::parse(text(args, "agent")?).context("unknown agent")
}

fn agents(args: &Value) -> Vec<AgentId> {
    args["agents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a.as_str().and_then(AgentId::parse))
        .collect()
}

async fn run(env: &Env, command: &str, args: &Value) -> Result<Value> {
    let projects = Settings::load(env)?.project_dirs;
    Ok(match command {
        "overview" => json!({
            "plugins": ops::plugin_status(env)?,
            "memory": memory::overview(env, &projects),
            "rules": memory::load_rules(env)?,
            "stats": gateway::total_stats(env),
            "ollama": store::ollama_tags().await,
            "language": Settings::load(env)?.language,
        }),
        "quota" => json!(ops::quota_all(env).await?),
        "pool" => {
            let query = args["query"].as_str().unwrap_or("").to_lowercase();
            let pool = ops::pool_list(env)?;
            let pick = |kind: &str| -> Vec<Value> {
                let all = pool[kind].as_array().cloned().unwrap_or_default();
                let mut hits: Vec<Value> = all
                    .into_iter()
                    .filter(|i| {
                        let blob = format!("{} {} {}", i["id"], i["name"], i["description"]["en"]).to_lowercase();
                        query.split_whitespace().all(|w| blob.contains(w))
                    })
                    .collect();
                hits.sort_by_key(|i| i["installed"].as_array().is_none_or(Vec::is_empty));
                hits.truncate(60);
                hits
            };
            json!({ "mcp": pick("mcp"), "skills": pick("skills") })
        }
        "pool-install" => {
            let values: BTreeMap<String, String> = serde_json::from_value(args["values"].clone()).unwrap_or_default();
            let gate = args["throughGateway"].as_bool().unwrap_or(true);
            json!(ops::pool_install(env, text(args, "kind")?, text(args, "id")?, &agents(args), gate, &values).await?)
        }
        "pool-remove" => json!(ops::pool_remove(env, text(args, "kind")?, text(args, "id")?, &agents(args))),
        "plugin-install" => json!(ops::plugin_install(env, agent(args)?)),
        "plugin-remove" => json!(ops::plugin_remove(env, agent(args)?)),
        "rules-preview" => {
            let rules: Vec<memory::Rule> = serde_json::from_value(args["rules"].clone())?;
            json!(memory::preview(env, &rules)?)
        }
        "rules-apply" => {
            let rules: Vec<memory::Rule> = serde_json::from_value(args["rules"].clone())?;
            memory::save_rules(env, &rules)?;
            json!(memory::apply(env, &rules)?)
        }
        "memory-edit" => {
            let edits: Vec<memory::Edit> = serde_json::from_value(args["edits"].clone())?;
            json!(memory::edit(env, &projects, &edits)?)
        }
        "memory-path" => json!(ops::memory_path(env, text(args, "path")?)?),
        _ => bail!("unknown command {command}"),
    })
}

pub fn main(argv: &[String]) -> Result<()> {
    let env = Env::system()?;
    let command = argv.first().map(String::as_str).unwrap_or("overview");
    let raw = match argv.get(1) {
        Some(a) => a.clone(),
        None => {
            let mut input = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
            input
        }
    };
    let args: Value = if raw.trim().is_empty() { json!({}) } else { serde_json::from_str(&raw)? };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let reply = match runtime.block_on(run(&env, command, &args)) {
        Ok(data) => json!({ "ok": true, "data": data }),
        Err(e) => json!({ "ok": false, "error": format!("{e:#}") }),
    };
    println!("{reply}");
    Ok(())
}
