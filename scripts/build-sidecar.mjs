import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";

const release = process.argv.includes("--release");
const host = /host: (\S+)/.exec(execFileSync("rustc", ["-vV"], { encoding: "utf8" }))[1];
execFileSync("cargo", ["build", "-p", "compact-mcp", ...(release ? ["--release"] : [])], { stdio: "inherit" });
mkdirSync("src-tauri/binaries", { recursive: true });
copyFileSync(`target/${release ? "release" : "debug"}/compact-mcp.exe`, `src-tauri/binaries/compact-mcp-${host}.exe`);

execFileSync("cargo", ["build", "-p", "alsore-agent", "--release", "--target-dir", "target/agent"], {
  stdio: "inherit",
  env: { ...process.env, RUSTFLAGS: "-C target-feature=+crt-static" },
});
copyFileSync("target/agent/release/alsore-agent.exe", `src-tauri/binaries/alsore-agent-${host}.exe`);
