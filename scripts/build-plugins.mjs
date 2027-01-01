import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";

const skills = JSON.parse(readFileSync("catalog/skills.json", "utf8"));
const commands = skills.filter((s) => s.kind === "command").map((s) => s.id);
const { version } = JSON.parse(readFileSync("brand.json", "utf8"));
const manifest = { name: "alsore", version, description: "Reverse engineering commands" };
const json = (path, value) => writeFileSync(path, JSON.stringify(value, null, 2) + "\n");

rmSync("dist-plugins", { recursive: true, force: true });
const targets = [
  ["claude", "skills", ".claude-plugin/plugin.json"],
  ["codex", "skills", "plugin.json"],
  ["antigravity", "skills", "plugin.json"],
  ["opencode", "commands", null],
];
for (const [target, folder, manifestPath] of targets) {
  const root = `dist-plugins/${target}`;
  mkdirSync(`${root}/${folder}`, { recursive: true });
  for (const id of commands) {
    const source = `plugins/shared/skills/${id}/SKILL.md`;
    if (folder === "commands") cpSync(source, `${root}/commands/${id}.md`);
    else cpSync(source, `${root}/skills/${id}/SKILL.md`);
  }
  if (manifestPath) {
    mkdirSync(`${root}/${manifestPath}`.replace(/\/[^/]+$/, ""), { recursive: true });
    json(`${root}/${manifestPath}`, manifest);
  }
}
console.log(`built ${targets.length} plugin folders in dist-plugins/`);
