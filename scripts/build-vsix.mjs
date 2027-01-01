import { execSync } from "node:child_process";
import { mkdirSync } from "node:fs";

mkdirSync("src-tauri/resources", { recursive: true });
execSync("pnpm dlx @vscode/vsce@4.1.1 package --no-dependencies --skip-license --allow-missing-repository --out ../../src-tauri/resources/alsore.vsix", {
  cwd: "extensions/vscode",
  stdio: "inherit",
});
