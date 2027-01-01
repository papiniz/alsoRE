import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, readFileSync } from "node:fs";

const { version } = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const payload = `target/release/bundle/nsis/alsoRE_${version}_x64-setup.exe`;
if (!existsSync(payload)) throw new Error(`build the app first: ${payload} is missing`);
execFileSync("cargo", ["build", "--release", "-p", "alsore-setup"], { stdio: "inherit" });
const out = `target/release/bundle/alsoRE-Setup_${version}_x64.exe`;
copyFileSync("target/release/alsore-setup.exe", out);
console.log(`setup: ${out}`);
