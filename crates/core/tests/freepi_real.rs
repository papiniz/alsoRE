use re_core::agents::AgentId;
use re_core::{catalog, installer, Env};

// Runs the real "Kur" write path for Freepi against the machine's own
// ~/.free-pi/agent, not a temp folder. Run with:
//   cargo test -p re-core --test freepi_real -- --ignored --nocapture
#[test]
#[ignore]
fn install_freepi_real() {
    let env = Env::system().unwrap();
    println!("home={:?}", env.home);
    println!("data={:?}", env.data);

    let skills = catalog::skills(&env).unwrap();
    let exe = env.data.join("bin/compact-mcp.exe");
    let skipped = installer::install_plugin(&env, &skills, AgentId::Freepi, &exe).unwrap();
    println!("skipped={skipped:?}");

    let info = re_core::agents::list(&env).into_iter().find(|a| a.id == AgentId::Freepi).unwrap();
    println!("detected={}", info.installed);
    println!("mcp={:?}", info.mcp_path);
    println!("rules={:?}", info.rules_path);
}

#[test]
#[ignore]
fn install_freepi_desktop_real() {
    let env = Env::system().unwrap();
    let skills = catalog::skills(&env).unwrap();
    let exe = env.data.join("bin/compact-mcp.exe");
    let skipped = installer::install_plugin(&env, &skills, AgentId::FreepiDesktop, &exe).unwrap();
    println!("skipped={skipped:?}");
    let info = re_core::agents::list(&env).into_iter().find(|a| a.id == AgentId::FreepiDesktop).unwrap();
    println!("detected={}", info.installed);
    println!("mcp={:?}", info.mcp_path);
    println!("rules={:?}", info.rules_path);
}
