import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";

const location = execFileSync(
  "powershell",
  ["-NoProfile", "-Command", "(Get-AppxPackage Microsoft.Winget.Source).InstallLocation"],
  { encoding: "utf8" },
).trim();
const db = new DatabaseSync(join(location, "Public", "index.db"), { readOnly: true });
const lookup = db.prepare("select id, name from packages where id = ?");

const HOMEPAGES = { "Hex-Rays.IDA.Free": "https://hex-rays.com/ida-free" };
const EXTRA = {
  "OpenJS.NodeJS.LTS": { aliases: ["OpenJS.NodeJS.22", "OpenJS.NodeJS.24", "OpenJS.NodeJS.26"] },
  "Hex-Rays.IDA.Free": { tag: "legacy" },
};

const apps = [
  {
    id: "ghidra", name: "Ghidra", category: "disasm", icon: "NationalSecurityAgency",
    github: { repo: "NationalSecurityAgency/ghidra", assetPrefix: "ghidra_", assetSuffix: ".zip" },
    depends: ["temurin-21-jdk"], homepage: "https://github.com/NationalSecurityAgency/ghidra",
    description: { en: "NSA's software reverse engineering suite", tr: "NSA'nın tersine mühendislik takımı" },
  },
  {
    id: "ida-pro", name: "IDA Pro", category: "disasm", icon: "HexRaysSA", tag: "paid",
    homepage: "https://hex-rays.com/ida-pro",
    description: { en: "Commercial disassembler and decompiler", tr: "Ticari disassembler ve decompiler" },
  },
];
const ids = new Set(apps.map((a) => a.id));
const seenWinget = new Set();
const names = new Set();
const missing = [];
let category = "";

const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");

for (const raw of readFileSync("catalog/apps.src.txt", "utf8").split(/\r?\n/)) {
  const line = raw.trim();
  if (!line || line.startsWith("#")) continue;
  if (line.startsWith("[")) {
    category = line.slice(1, -1);
    continue;
  }
  const [winget, icon, en, tr] = line.split("|");
  if (seenWinget.has(winget)) continue;
  const row = lookup.get(winget);
  if (!row) {
    missing.push(winget);
    continue;
  }
  const nameKey = `${row.name}|${en}`.toLowerCase();
  if (names.has(nameKey)) continue;
  names.add(nameKey);
  seenWinget.add(winget);
  let id = slug(winget.split(".").slice(1).join("-") || winget);
  if (ids.has(id)) id = slug(winget);
  ids.add(id);
  const logo = icon === "github" && !winget.startsWith("GitHub.") ? undefined : icon;
  apps.push({
    id,
    name: row.name,
    category,
    winget,
    icon: logo,
    homepage: HOMEPAGES[winget],
    description: { en, tr },
    ...EXTRA[winget],
  });
}

const WANTED = [
  ["disasm", 60, ["reverse-engineering", "disassembler", "decompiler"]],
  ["debuggers", 40, ["debugger", "debugging"]],
  ["hex", 30, ["hex-editor", "diff"]],
  ["forensics", 40, ["forensics", "malware-analysis", "data-recovery"]],
  ["security", 150, ["security", "pentest", "encryption", "password-manager", "privacy"]],
  ["network", 150, ["network", "networking", "proxy", "vpn", "ssh", "http"]],
  ["vm", 50, ["virtualization", "emulator"]],
  ["compiler", 50, ["compiler", "build-tool", "build-system"]],
  ["vcs", 50, ["git", "version-control"]],
  ["models", 60, ["llm", "local-llm", "ollama"]],
  ["editor", 140, ["ide", "editor", "terminal", "code-editor"]],
  ["system", 100, ["sysadmin", "system-tools", "system-monitor", "windows-utility"]],
  ["devtool", 220, ["developer-tools", "programming", "development", "database", "android", "devtools"]],
];

const tagged = db.prepare(
  "select p.id, p.name, p.moniker, p.latest_version as version from packages p " +
  "join tags2_map m on m.package = p.rowid join tags2 t on t.rowid = m.tag where t.tag = ?",
);

const SKIP = /(\.(preview|beta|nightly|canary|insiders?|dev|rc|alpha|eap|lts|portable|runtime|redistributable|redist|symbols|deps?)$)|(\.[a-z]{2}(-[a-z]{2})?$)|vcredist|\.sdk\.\d|language ?pack/i;

const candidates = [];
for (const [cat, limit, tags] of WANTED) {
  const found = new Map();
  for (const tag of tags) {
    for (const row of tagged.all(tag)) {
      const hit = found.get(row.id) ?? { ...row, matches: 0 };
      hit.matches += 1;
      found.set(row.id, hit);
    }
  }
  const ranked = [...found.values()]
    .filter((r) => !SKIP.test(r.id) && !seenWinget.has(r.id))
    .sort((a, b) => Number(!!b.moniker) - Number(!!a.moniker) || b.matches - a.matches || a.name.localeCompare(b.name));
  let taken = 0;
  for (const row of ranked) {
    if (taken >= Math.ceil(limit * 1.25)) break;
    if (names.has(row.name.toLowerCase())) continue;
    names.add(row.name.toLowerCase());
    seenWinget.add(row.id);
    candidates.push({ ...row, category: cat, limit });
    taken += 1;
  }
}

const field = (text, key) =>
  new RegExp(`^${key}:[ \\t]*(.+)$`, "m").exec(text)?.[1].trim().replace(/^["']|["']$/g, "");

async function manifest(row) {
  const path = `${row.id[0].toLowerCase()}/${row.id.split(".").join("/")}/${row.version}/${row.id}.locale.en-US.yaml`;
  const url = `https://raw.githubusercontent.com/microsoft/winget-pkgs/master/manifests/${path.split("/").map(encodeURIComponent).join("/")}`;
  for (let attempt = 0; attempt < 3; attempt++) {
    try {
      const response = await fetch(url);
      if (response.status === 404) return null;
      if (response.ok) return await response.text();
    } catch {
    }
    await new Promise((r) => setTimeout(r, 1000 * (attempt + 1)));
  }
  return null;
}

const queue = [...candidates];
await Promise.all(Array.from({ length: 16 }, async () => {
  while (queue.length) {
    const row = queue.shift();
    row.text = await manifest(row);
  }
}));

const count = {};
for (const row of candidates) {
  if (!row.text || (count[row.category] ?? 0) >= row.limit) continue;
  const about = field(row.text, "ShortDescription") ?? "";
  const foreign = [...about].filter((c) => c.charCodeAt(0) > 0x2e7f).length;
  if (about.length < 8 || foreign > about.length / 10) continue;
  const home = [field(row.text, "PackageUrl"), field(row.text, "PublisherUrl")].find((u) => /^https:\/\/[^\s]+$/.test(u ?? ""));
  const account = /^https:\/\/(?:www\.)?github\.com\/([\w.-]+)/.exec(home ?? "")?.[1];
  let logo = account;
  if (!logo && home) {
    try {
      logo = `${new URL(home).origin}/favicon.ico`;
    } catch {
      logo = undefined;
    }
  }
  let id = slug(row.id);
  if (ids.has(id)) continue;
  ids.add(id);
  count[row.category] = (count[row.category] ?? 0) + 1;
  apps.push({
    id,
    name: row.name,
    category: row.category,
    winget: row.id,
    icon: logo,
    homepage: home,
    description: { en: about.length > 200 ? `${about.slice(0, 197).trimEnd()}...` : about },
  });
}

writeFileSync("catalog/apps.json", "[\n" + apps.map((a) => JSON.stringify(a)).join(",\n") + "\n]\n");
console.log(`${apps.length} applications; not in the index: ${missing.join(", ") || "none"}`);
console.log(count);
console.log(["temurin-21-jdk", "x64dbg", "ollama"].map((id) => `${id}:${ids.has(id)}`).join(" "));
