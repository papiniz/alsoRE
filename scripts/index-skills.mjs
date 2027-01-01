import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";

const LICENSES = {
  "mukul975/Anthropic-Cybersecurity-Skills": "Apache-2.0",
  "trailofbits/skills": "CC-BY-SA-4.0",
  "github/awesome-copilot": "MIT",
  "wshobson/agents": "MIT",
  "anthropics/skills": "Apache-2.0",
  "ljagiello/ctf-skills": "MIT",
  "SimoneAvogadro/android-reverse-engineering-skill": "Apache-2.0",
  "obra/superpowers": "MIT",
};

const CATEGORIES = [
  ["ctf", /\bctf\b|capture.the.flag|crackme/],
  ["malware", /malware|ransomware|yara|trojan|rootkit|botnet|c2\b|command.and.control|phishing|cobalt.?strike|stealer|\brat\b/],
  ["reversing", /reverse.engineer|reversing|decompil|disassembl|ghidra|\bida\b|radare|x64dbg|frida|binary.analysis|firmware|\bpe file|\belf\b|unpack|obfuscat|dwarf/],
  ["exploit", /exploit|\bpwn|fuzz|shellcode|\brop\b|overflow|privilege.escalation|red.team|penetration|pentest|offensive|bypass/],
  ["forensics", /forensic|memory.dump|volatility|disk.image|timeline|evidence|artifact.analysis|autopsy/],
  ["mobile", /android|\bios\b|\bapk\b|swift|kotlin|flutter|react.native|mobile/],
  ["web", /web.app|\bxss\b|sql.injection|\bcsrf\b|\bssrf\b|\bapi\b.secur|burp|owasp|\bjwt\b|oauth|web.secur/],
  ["network", /network|packet|pcap|wireshark|dns|firewall|\btls\b|traffic|vpn|wireless|wifi|zeek|suricata/],
  ["cloud", /cloud|\baws\b|azure|\bgcp\b|kubernetes|docker|container|terraform|serverless|devops|ci\/cd|pipeline/],
  ["identity", /active.directory|kerberos|identity|\biam\b|ldap|entra|okta|credential|authentication|zero.trust/],
  ["defense", /threat|incident|\bsoc\b|siem|detection|hunting|compliance|audit|vulnerab|hardening|security|risk|encrypt|crypto/],
  ["testing", /\btest|\bqa\b|debug|code.review|\blint/],
  ["ai", /\bagent|\bllm|prompt|\bmcp\b|\bai\b|machine.learning|\brag\b|embedding|model/],
  ["data", /database|\bsql\b|\bdata\b|analytics|postgres|mongodb/],
  ["design", /design|frontend|\bui\b|\bux\b|css|react|vue|svelte|angular|animation/],
  ["docs", /document|\bdocx?\b|\bpdf\b|\bpptx\b|xlsx|markdown|writing|diagram|report/],
];

function frontmatter(text) {
  const match = /^\uFEFF?---\r?\n([\s\S]*?)\r?\n---/.exec(text);
  if (!match) return {};
  const out = {};
  const lines = match[1].split(/\r?\n/);
  for (let i = 0; i < lines.length; i++) {
    const field = /^(name|description):\s*(.*)$/.exec(lines[i]);
    if (!field) continue;
    let value = field[2].trim();
    if (/^[>|][+-]?$/.test(value) || value === "") {
      const parts = [];
      while (i + 1 < lines.length && /^\s+\S/.test(lines[i + 1])) parts.push(lines[++i].trim());
      value = parts.join(" ");
    } else {
      while (i + 1 < lines.length && /^\s+\S/.test(lines[i + 1])) value += " " + lines[++i].trim();
    }
    out[field[1]] = value.replace(/^["']|["']$/g, "");
  }
  return out;
}

const slug = (s) => s.toLowerCase().replace(/[^a-z0-9_]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 56);

function* walk(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === ".git") continue;
    const path = join(dir, entry.name);
    if (entry.isDirectory()) yield* walk(path);
    else if (entry.name === "SKILL.md") yield path;
  }
}

const root = process.argv[2];
const repos = [];
const skills = [];
const ids = new Set();
for (const [repo, license] of Object.entries(LICENSES)) {
  const dir = join(root, repo.replace("/", "_"));
  const commit = execFileSync("git", ["-C", dir, "rev-parse", "HEAD"], { encoding: "utf8" }).trim();
  const index = repos.push({ repo, commit, license }) - 1;
  const seen = new Set();
  for (const file of [...walk(dir)].sort()) {
    const meta = frontmatter(readFileSync(file, "utf8"));
    const folder = relative(dir, file).replace(/\\/g, "/").replace(/\/?SKILL\.md$/, "");
    const name = meta.name || folder.split("/").pop();
    const description = (meta.description || "").replace(/\s+/g, " ").trim();
    const key = `${name}\u0000${description}`;
    if (!folder || !name || !description || seen.has(key)) continue;
    seen.add(key);
    let id = slug(name);
    if (!id) continue;
    if (ids.has(id)) id = slug(`${id}-${repo.split("/")[0]}`);
    for (let n = 2; ids.has(id); n++) id = slug(`${name.slice(0, 40)}-${n}`);
    ids.add(id);
    const text = `${name} ${folder} ${description}`.toLowerCase().replace(/[-_]/g, " ");
    const category = repo === "ljagiello/ctf-skills" ? "ctf" : (CATEGORIES.find(([, re]) => re.test(text))?.[0] ?? "development");
    const short = description.length > 220 ? `${description.slice(0, 217).trimEnd()}...` : description;
    skills.push([id, index, folder, category, short]);
  }
}
skills.sort((a, b) => a[0].localeCompare(b[0]));
writeFileSync("catalog/skill-index.json", JSON.stringify({ repos, skills }) + "\n");

const counts = {};
for (const s of skills) counts[s[3]] = (counts[s[3]] ?? 0) + 1;
console.log(`${skills.length} skills from ${repos.length} repositories`, counts);
