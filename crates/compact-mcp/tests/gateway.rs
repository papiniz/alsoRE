use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use re_core::agents::AgentId;
use re_core::gateway::{total_stats, GatewayConfig, Route};
use re_core::mcpcfg::McpSpec;
use serde_json::{json, Value};

#[test]
fn routes_compacts_pages_and_records_savings() {
    let root = std::env::temp_dir().join(format!("re-gateway-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let mut env = re_core::Env::rooted(&root);
    env.data = root.join("data");
    let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-server.mjs");
    let mut config = GatewayConfig { max_chars: 2000, ..Default::default() };
    config.servers.insert(
        "fake".into(),
        Route {
            spec: McpSpec { command: "node".into(), args: vec![fake.into()], env: Default::default() },
            agents: [AgentId::Codex].into(),
            cacheable: true,
        },
    );
    config.save(&env).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_compact-mcp"))
        .args(["--agent", "codex"])
        .env("RE_DATA_DIR", &env.data)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut id = 0;
    let mut call = |name: &str, args: Value| -> (String, bool) {
        id += 1;
        let request = json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}});
        writeln!(stdin, "{request}").unwrap();
        let reply: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        let result = &reply["result"];
        (result["content"][0]["text"].as_str().unwrap().to_string(), result["isError"] == true)
    };

    let (found, _) = call("re_search_tools", json!({"query":"decompile"}));
    assert!(found.contains("fake.decompile (read)"), "{found}");

    let (first, error) = call("re_read", json!({"tool":"fake.decompile"}));
    assert!(!error && first.starts_with("nop  [x50]"), "{first}");
    assert!(first.contains("[page 1 of "), "{first}");
    let (second, _) = call("re_more", json!({"handle":1,"page":2}));
    assert!(second.contains("[page 2 of "));

    let (again, _) = call("re_read", json!({"tool":"fake.decompile"}));
    assert_eq!(again.lines().next(), first.lines().next());

    let (refused, error) = call("re_read", json!({"tool":"fake.rename"}));
    assert!(error && refused.contains("use re_call"));
    let (done, error) = call("re_call", json!({"tool":"fake.rename"}));
    assert!(!error && done.contains("call 2"), "{done}");

    drop(call);
    drop(stdin);
    child.wait().unwrap();
    let stats = total_stats(&env);
    assert_eq!(stats.calls, 3);
    assert!(stats.chars_out < stats.chars_in);
    assert!(stats.chars_out > (first.len() + second.len()) as u64, "later pages must be counted");
    assert!(stats.schema_chars_full > 0);
    let _ = std::fs::remove_dir_all(root);
}
