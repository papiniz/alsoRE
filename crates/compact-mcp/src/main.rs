mod compact;
mod ctl;
mod server;

use re_core::agents::AgentId;
use std::io::{BufRead, Write};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "ctl") {
        return ctl::main(&args[2..]);
    }
    let agent = args
        .iter()
        .position(|a| a == "--agent")
        .and_then(|i| args.get(i + 1))
        .and_then(|a| AgentId::parse(a));
    let mut server = server::Server::new(re_core::Env::system()?, agent);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        let reply = match serde_json::from_str::<serde_json::Value>(&line) {
            Ok(message) => server.handle(&message),
            Err(_) if line.trim().is_empty() => None,
            Err(_) => Some(serde_json::json!({
                "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "parse error" }
            })),
        };
        if let Some(reply) = reply {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}
