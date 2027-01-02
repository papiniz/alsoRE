const now = Math.floor(Date.now() / 1000);
const text = (s: string) => ({ tr: s, en: s, de: s, ru: s });
let settings = { showArt: true, vtAuto: false, toolDirs: {}, language: new URLSearchParams(location.search).get("lang"), theme: new URLSearchParams(location.search).get("theme") ?? "dark", downloadDir: null, liveQuota: [], projectDirs: [], checkUpdates: false };

const table: Record<string, (args: any) => unknown> = {
  app_info: () => ({ version: "1.0.0", dataDir: "C:\\Users\\you\\AppData\\Roaming\\dev.alsore.app", updatesConfigured: false }),
  get_settings: () => settings,
  monitor_start: () => "1",
  kernel_state: () => ({ ready: false, folder: "C:\\Users\\you\\AppData\\Roaming\\alsoRE\\drivers\\alsore-mon" }),
  monitor_report: () => ({"phase": "done", "elapsed": 120, "total": 120, "findings": [{"id": "persistence", "severity": "high", "attack": ["T1547.001"], "evidence": ["HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run: Updater = C:\\Users\\WDAGUtilityAccount\\AppData\\Roaming\\updater.exe"]}, {"id": "sent", "severity": "high", "attack": ["T1041"], "evidence": ["POST https://exfil-test.example/upload (36 B): secret=hunter2&from=WDAG", "198.51.100.9:8081 (25 B): BOT|HELLO|DESKTOP-7QK2M4P"]}, {"id": "vmcheck", "severity": "medium", "attack": ["T1497.001"], "evidence": ["powershell.exe (3776): select * from Win32_ComputerSystem"]}, {"id": "discovery", "severity": "low", "attack": ["T1033"], "evidence": ["whoami /all"]}], "processes": [{"pid": 3776, "ppid": 1, "depth": 0, "image": "powershell.exe", "cmd": "powershell.exe -File sample.ps1", "decoded": null, "ended": true}, {"pid": 3752, "ppid": 3776, "depth": 1, "image": "updater.exe", "cmd": "C:\\Users\\WDAGUtilityAccount\\AppData\\Roaming\\updater.exe", "decoded": null, "ended": true}], "connections": [{"process": "powershell.exe (3776)", "target": "exfil-test.example", "port": 443, "udp": false}], "domains": ["exfil-test.example"], "requests": [{"process": "powershell.exe (3776)", "method": "POST", "url": "https://exfil-test.example/upload", "headers": "Host: exfil-test.example", "body": "secret=hunter2", "size": 14, "ja3": "e7d705a3286e19ea42f587b344ee6865"}], "files": [{"process": "powershell.exe (3776)", "op": "create", "path": "C:\\Users\\WDAGUtilityAccount\\AppData\\Roaming\\updater.exe"}], "drops": [{"path": "C:\\Users\\WDAGUtilityAccount\\AppData\\Roaming\\updater.exe", "size": 98304, "sha256": "23240ef9f8b0a9a324110b1c2331de31dc1b0e08f5359cb707e51a939af56cd3", "program": true, "saved": true}], "registry": [], "tls": [{"process": "powershell.exe (3776)", "ja3": "e7d705a3286e19ea42f587b344ee6865", "sni": "exfil-test.example", "completed": true}], "persistence": [["HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run", "Updater = updater.exe"]], "scripts": ["Write-Output 'decoded stage'"], "notes": []}),
  prerequisites: () => (new URLSearchParams(location.search).has("missing") ? ["winget", "node", "uv"] : []),
  save_settings: (a) => (settings = a.settings),
  jobs_list: () => [{ id: 1, key: "app:ghidra", title: "Ghidra", status: "running", done: 210e6, total: 480e6, log: ["ghidra_PUBLIC.zip"] }],
  agents_list: () =>
    ["claude-code", "codex", "opencode", "antigravity", "antigravity-ide"].map((id) => ({
      id, name: id, installed: id !== "codex", mcp_path: "", rules_path: "",
    })),
  store_list: () => ({
    winget: "v1.29",
    error: null,
    installed_ids: [],
    apps: [
      ["ghidra", "Ghidra", "disasm", false, "NationalSecurityAgency"], ["x64dbg", "x64dbg", "debuggers", true, "x64dbg"], ["die-engine", "Detect It Easy", "pe", true, "horsicq"],
      ["pe-bear", "PE-bear", "pe", false, "hasherezade"], ["imhex", "ImHex", "hex", false, "WerWolv"], ["wireshark", "Wireshark", "network", false, "wireshark"],
      ["cutter", "Cutter", "disasm", true, "rizinorg"], ["python", "Python 3.14", "language", true, "python"], ["llvm", "LLVM", "compiler", false, "llvm"], ["ollama", "Ollama", "models", false, "ollama"], ["ida-pro", "IDA Pro", "disasm", true, "HexRaysSA"],
    ].map(([id, name, category, installed, icon]) => ({
      id, name, category, installed, icon, winget: id === "ghidra" ? null : `Vendor.${id}`, description: text(`${name} sample description for the preview.`),
      github: id === "ghidra" ? { repo: "NationalSecurityAgency/ghidra" } : null, homepage: "https://example.com", tag: null, path: null,
    })),
  }),
  tool_plugins: () => ({
    hosts: { x64dbg: { found: true, dir: "C:\\x64dbg\\release", version: null }, ida: { found: true, dir: "C:\\ida", version: "9.2" }, ghidra: { found: false, dir: null, version: null } },
    installed: { scyllahide: { version: "v1.4", verified: false, files: [] } },
    plugins: [["scyllahide", "x64dbg", "ScyllaHide", "x64dbg", "asset"], ["titanhide", "x64dbg", "TitanHide", "mrexodia", "asset"], ["hrtng", "ida", "hrtng", "KasperskyLab", "asset"], ["diaphora", "ida", "Diaphora", "joxeankoret", "guide"]]
      .map(([id, host, name, owner, mode]) => ({ id, host, name, repo: `${owner}/${name}`, mode, description: text("Sample plugin description."), note: null })),
  }),
  app_details: () => ({ version: "1.0", homepage: "https://example.com", description: "A longer description read from the package manifest.", license: "MIT", publisher: "Vendor" }),
  winget_search: (a) => [{ id: `Other.${a.query}`, name: `${a.query} tools`, version: "2.0" }],
  registry_search: () => [{ id: "ghidra-x", name: "Ghidra X", description: { en: "A registry entry." }, homepage: "https://github.com/example/x", license: "", version: "1.0.0", command: "uvx", args: ["ghidra-x==1.0.0"], env: {}, requires: ["uv"], custom: false, category: "registry", manual: false, ask: [], installed: [], throughGateway: false, missing: null }],
  memory_overview: () => ({
    agents: [
      { agent: "claude-code", detected: true, servers: ["ida", "re-gateway"], skills: ["triage", "strings"] },
      { agent: "opencode", detected: true, servers: ["unityMCP"], skills: ["apk-re"] },
      { agent: "antigravity", detected: true, servers: [], skills: [] },
    ],
    documents: [
      { agent: "claude-code", path: "C:\\Users\\you\\.claude\\CLAUDE.md", label: "CLAUDE.md", kind: "rules", exists: true, title: "CLAUDE.md", description: "", project: null, size: 420, modified: now - 3600,
        items: [{ start: 2, end: 2, section: "Style", text: "Keep answers short.", bullet: true, managed: false }, { start: 3, end: 3, section: "Style", text: "Ask before patching binaries.", bullet: true, managed: false }, { start: 9, end: 9, section: "Rules", text: "Do not: run samples on the host", bullet: true, managed: true }] },
      { agent: "claude-code", path: "m", label: "p / notes.md", kind: "memory", exists: true, title: "triage-notes", description: "How the user likes triage reports", project: "C:\\work\\sample", size: 900, modified: now - 90000,
        items: [{ start: 5, end: 5, section: "", text: "Reports start with the verdict.", bullet: false, managed: false }] },
    ],
  }),
  gateway_stats: () => ({ calls: 48, charsIn: 1_920_000, charsOut: 262_000, schemaCharsFull: 91_000, schemaCharsGateway: 1_900, updated: now }),
  quota_get: () => [
    { agent: "claude-code", source: "live", observedAt: now - 40, windows: [{ label: "5h", usedPercent: 38, resetsAt: now + 7800 }, { label: "7d", usedPercent: 81, resetsAt: now + 260000 }], tokens5h: { input: 182000, output: 41000, cacheRead: 2400000, cacheWrite: 90000 }, tokens7d: { input: 1500000, output: 370000, cacheRead: 21000000, cacheWrite: 800000 }, liveSupported: true, detected: true, note: null },
    { agent: "codex", source: "none", observedAt: null, windows: [], tokens5h: null, tokens7d: null, liveSupported: true, detected: true, note: null },
    { agent: "antigravity", source: "none", observedAt: null, windows: [], tokens5h: null, tokens7d: null, liveSupported: true, detected: true, note: "antigravity-not-running" },
  ],
  hf_search: (a) =>
    ["Qwen/Qwen-Coder-GGUF", "unsloth/Small-Instruct-GGUF", "bartowski/Reasoner-GGUF", "lmstudio-community/Tiny-GGUF"].map((id, i) => ({
      id: a.kind === "abliterated" ? id.replace("-GGUF", "-abliterated-GGUF") : id,
      downloads: 482100 >> i, likes: 3100 >> i, abliterated: a.kind === "abliterated", gated: i === 2,
    })),
  hf_files: () => ({ ram: 32e9, vram: 12e9, variants: [{ name: "m-Q4_K_M.gguf", quant: "Q4_K_M", size: 5.2e9, parts: [] }, { name: "m-Q8_0.gguf", quant: "Q8_0", size: 14e9, parts: [] }, { name: "m-F16.gguf", quant: "F16", size: 62e9, parts: [] }] }),
  models_local: () => ({ files: [{ repo: "example/Qwen-Coder-GGUF", name: "m-Q4_K_M.gguf", path: "C:\\m.gguf", size: 5.2e9 }], ollama: { installed: true, running: true, models: [{ name: "qwen-coder:latest", size: 5.2e9 }] } }),
  hf_token_has: () => false,
  pool_list: () => ({
    mcp: [
      { id: "ida-mcp", name: "IDA MCP (Hex-Rays)", description: text("Official Hex-Rays server for IDA."), homepage: "https://example.com", license: "Hex-Rays", version: "plugin", command: "uv", args: ["run"], env: {}, requires: ["IDA Pro", "uv"], custom: false, installed: ["claude-code"], throughGateway: true, missing: null, category: "reversing", manual: false, ask: [] },
      { id: "pyghidra-mcp", name: "PyGhidra MCP", description: text("Headless static analysis with Ghidra."), homepage: "https://example.com", license: "see repository", version: "0.3.0", command: "uvx", args: ["pyghidra-mcp==0.3.0"], env: {}, requires: ["Ghidra"], custom: false, installed: [], throughGateway: false, missing: "GHIDRA_INSTALL_DIR", category: "reversing", manual: false, ask: [] },
      { id: "virustotal-mcp", name: "VirusTotal MCP", description: text("Reputation lookups."), homepage: "https://github.com/x/y", license: "MIT", version: "1.0", command: "cmd", args: ["/c", "npx"], env: {}, requires: ["Node.js"], custom: false, installed: [], throughGateway: false, missing: null, category: "threat", manual: false, ask: ["VIRUSTOTAL_API_KEY"] },
    ],
    skills: [
      { id: "triage", kind: "command", description: text("First look at a file."), custom: false, installed: ["opencode"], category: "reversing", remote: null },
      { id: "analyzing-packed-malware", kind: "skill", description: { en: "Unpack and analyse a packed sample." }, custom: false, installed: [], category: "malware", remote: { repo: "mukul975/Anthropic-Cybersecurity-Skills", commit: "80a9124e68", path: "skills/x", license: "Apache-2.0" } },
    ],
  }),
  plugins_status: () => ({
    agents: ["claude-code", "codex", "opencode", "antigravity", "antigravity-ide"].map((id) => ({ agent: id, name: id, detected: id !== "codex", installed: id === "claude-code" })),
    ides: [{ id: "antigravity-ide", name: "Antigravity IDE", found: true }, { id: "vscode", name: "VS Code", found: true }],
    commands: ["triage", "analyze-func", "strings", "unpack-check", "rename-pass", "re-report"],
  }),
  rules_get: () => [{ id: "1", kind: "dont", text: "Run unknown samples on the host", agents: ["claude-code", "opencode"] }],
  rules_preview: () => [{ agents: ["claude-code"], path: "C:\\Users\\you\\.claude\\CLAUDE.md", before: "# Mine\nkeep\n", after: "# Mine\nkeep\n\n## Rules\n- Do not: Run unknown samples on the host\n", warning: null }],
  memory_list: () => [
    { agent: "claude-code", path: "a", label: "CLAUDE.md", kind: "rules", exists: true, size: 420, modified: now - 3600 },
    { agent: "codex", path: "b", label: "AGENTS.md", kind: "rules", exists: false, size: 0, modified: 0 },
    { agent: "claude-code", path: "c", label: "project / MEMORY.md", kind: "memory", exists: true, size: 900, modified: now - 90000 },
  ],
  memory_read: () => "# Notes\n\n- Prefer small decompile requests.\n",
  backups_list: () => [{ id: "1", path: "C:\\Users\\you\\.claude\\CLAUDE.md", existed: true, time: now - 600, reason: "shared rules" }],
};

Object.assign(table, {
  prompts_get: () => [{ id: "1", title: "Örnek not", text: "{dosya} için bulduklarını kanıtlarıyla özetle." }],
  vt_key_has: () => true,
  vt_lookup: () => ({ found: true, malicious: 41, suspicious: 1, total: 71, label: "trojan.sample/generic", kind: "Win32 EXE", names: ["sample.exe"], tags: ["peexe", "upx"], firstSeen: now - 9e6, lastAnalysis: now - 4e4, engines: [["EngineA", "Trojan.Generic"], ["EngineB", "Malware"]], link: "https://www.virustotal.com" }),
  workbench_info: () => ({ tools: [{ id: "ida", name: "IDA", runs: false }, { id: "x64dbg", name: "x64dbg", runs: true }], sandbox: { available: true, tools: [["x64dbg", "x64dbg"], ["die", "Detect It Easy"]] } }),
  triage_analyze: () => ({
    path: "C:\\samples\\sample.exe", name: "sample.exe", size: 482304, md5: "9e107d9d372bb6826bd81d3542a419d6", sha1: "2fd4e1c67a2d28fced849ee1bb76e7391b93eb12", sha256: "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592",
    format: "PE32+", arch: "x86-64", entry: 0x1400, timestamp: now - 900000, entropy: 6.42, dotnet: false,
    protections: [["ASLR", true], ["DEP", true], ["CFG", false]],
    sections: [{ name: ".text", virtualSize: 200000, rawSize: 200192, entropy: 6.4, flags: "rx" }, { name: "UPX1", virtualSize: 90000, rawSize: 88000, entropy: 7.9, flags: "rwx" }],
    imports: [{ name: "KERNEL32.dll", functions: ["CreateFileW", "VirtualAllocEx", "IsDebuggerPresent"] }], exports: [],
    capabilities: { injection: ["VirtualAllocEx"], antidebug: ["IsDebuggerPresent"], files: ["CreateFileW"] },
    strings: [{ offset: 4096, value: "http://example.org/gate", kind: "url", wide: false }, { offset: 5000, value: "This program cannot be run in DOS mode.", kind: "plain", wide: false }], stringCount: 1240,
    packer: { names: ["UPX"], source: "heuristic" },
  }),
  kits_list: () => [{ id: "malware", name: text("Malware analysis"), description: text("Static and dynamic triage."), apps: ["ghidra", "x64dbg"], plugins: ["scyllahide"], mcp: ["ida-mcp"], skills: ["triage"] }],
  updates_check: () => ({ items: [{ kind: "app", id: "x64dbg.x64dbg", name: "x64dbg", current: "2026.04.01", latest: "2026.05.27" }], errors: [] }),
});

export function mock(command: string, args?: unknown): unknown {
  const handler = table[command];
  return handler ? handler(args) : null;
}
