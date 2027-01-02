import { invoke, isTauri } from "@tauri-apps/api/core";

export type AgentId = "claude-code" | "codex" | "opencode" | "antigravity" | "antigravity-ide" | "freepi" | "freepi-desktop";

export const agentNames: Record<AgentId, string> = {
  "claude-code": "Claude Code",
  codex: "Codex",
  opencode: "OpenCode",
  antigravity: "Antigravity",
  "antigravity-ide": "Antigravity IDE",
  freepi: "Freepi",
  "freepi-desktop": "Freepi Desktop",
};
export const allAgents = Object.keys(agentNames) as AgentId[];

export interface AppInfo { version: string; dataDir: string; updatesConfigured: boolean }
export interface Settings {
  language: string | null;
  theme: string;
  downloadDir: string | null;
  liveQuota: string[];
  projectDirs: string[];
  checkUpdates: boolean;
  toolDirs: Record<string, string>;
  showArt: boolean;
  vtAuto: boolean;
}
export interface Job {
  id: number;
  key: string;
  title: string;
  status: "running" | "done" | "failed" | "cancelled";
  done: number;
  total: number;
  log: string[];
}
export interface AgentInfo { id: AgentId; name: string; installed: boolean; mcp_path: string; rules_path: string }
export interface StoreApp {
  id: string;
  name: string;
  category: string;
  winget: string | null;
  github: { repo: string } | null;
  homepage: string | null;
  icon: string | null;
  description: Text;
  tag: "legacy" | "paid" | null;
  installed: boolean;
  path: string | null;
}
export interface Store { winget: string | null; apps: StoreApp[]; installed_ids: string[]; error: string | null }
export interface Package { id: string; name: string; version: string }
export interface Details { version: string; homepage: string | null; description: string | null; license: string | null; publisher: string | null }
export interface ToolPlugin {
  id: string;
  host: "x64dbg" | "ida" | "ghidra" | "cutter" | "binja" | "burp" | "imhex";
  name: string;
  repo: string;
  mode: "asset" | "source" | "archive" | "binja" | "bapp" | "imhex" | "bundled" | "guide";
  ida: string | null;
  category: string | null;
  homepage: string | null;
  description: Text;
  note: Text | null;
}
export interface ToolPlugins {
  plugins: ToolPlugin[];
  installed: Record<string, { version: string; verified: boolean; files: string[] }>;
  hosts: Record<string, { found: boolean; dir: string | null; version: string | null }>;
}
export interface Model { id: string; downloads: number; likes: number; abliterated: boolean; gated: boolean }
export interface Variant { name: string; quant: string; size: number; parts: { path: string }[] }
export interface Files { variants: Variant[]; ram: number; vram: number | null }
export interface LocalModels {
  files: { repo: string; name: string; path: string; size: number }[];
  ollama: { installed: boolean; running: boolean; models: { name: string; size: number }[] };
}
export type Text = Record<string, string>;
export interface McpItem {
  id: string;
  name: string;
  description: Text;
  homepage: string;
  license: string;
  version: string;
  command: string;
  args: string[];
  env: Record<string, string>;
  requires: string[];
  custom: boolean;
  category: string;
  manual: boolean;
  ask: string[];
  installed: AgentId[];
  throughGateway: boolean;
  missing: string | null;
}
export interface SkillItem {
  id: string;
  kind: string;
  description: Text;
  custom: boolean;
  category: string;
  remote: { repo: string; commit: string; path: string; license: string } | null;
  installed: AgentId[];
}
export interface Pool { mcp: McpItem[]; skills: SkillItem[] }
export interface Outcome { agent: AgentId; error: string | null; skipped: string[] }
export interface Plugins {
  agents: { agent: AgentId; name: string; detected: boolean; installed: boolean }[];
  ides: { id: string; name: string; found: boolean }[];
  commands: string[];
}
export interface GatewayStats {
  calls: number;
  charsIn: number;
  charsOut: number;
  schemaCharsFull: number;
  schemaCharsGateway: number;
  updated: number;
}
export interface MemoryFile {
  agent: AgentId;
  path: string;
  label: string;
  kind: "rules" | "memory";
  exists: boolean;
  size: number;
  modified: number;
}
export interface Rule { id: string; kind: "do" | "dont"; text: string; agents: AgentId[] }
export interface Change { agents: AgentId[]; path: string; before: string | null; after: string | null; warning: string | null }
export interface Backup { id: string; path: string; existed: boolean; time: number; reason: string }
export interface Tokens { input: number; output: number; cacheRead: number; cacheWrite: number }
export interface AgentQuota {
  agent: AgentId;
  source: "live" | "local" | "none";
  observedAt: number | null;
  windows: { label: string; usedPercent: number; resetsAt: number | null }[];
  tokens5h: Tokens | null;
  tokens7d: Tokens | null;
  liveSupported: boolean;
  detected: boolean;
  note: string | null;
}
export interface Item { start: number; end: number; section: string; text: string; bullet: boolean; managed: boolean }
export interface MemoryDocument {
  agent: AgentId;
  path: string;
  label: string;
  kind: "rules" | "memory";
  exists: boolean;
  title: string;
  description: string;
  project: string | null;
  size: number;
  modified: number;
  items: Item[];
}
export interface MemoryOverview {
  agents: { agent: AgentId; detected: boolean; servers: string[]; skills: string[] }[];
  documents: MemoryDocument[];
}

export interface TriageReport {
  path: string;
  name: string;
  size: number;
  md5: string;
  sha1: string;
  sha256: string;
  format: string;
  arch: string;
  entry: number | null;
  timestamp: number | null;
  entropy: number;
  dotnet: boolean;
  protections: [string, boolean][];
  sections: { name: string; virtualSize: number; rawSize: number; entropy: number; flags: string }[];
  imports: { name: string; functions: string[] }[];
  exports: string[];
  capabilities: Record<string, string[]>;
  strings: { offset: number; value: string; kind: string; wide: boolean }[];
  stringCount: number;
  packer: { names: string[]; source: "die" | "heuristic" };
}
export interface Workbench {
  tools: { id: string; name: string; runs: boolean }[];
  sandbox: { available: boolean; tools: [string, string][] };
}
export interface Kit { id: string; name: Text; description: Text; apps: string[]; plugins: string[]; mcp: string[]; skills: string[] }
export interface Selection {
  apps: string[];
  plugins: string[];
  mcp: { id: string; agents: AgentId[]; throughGateway: boolean }[];
  skills: { id: string; agents: AgentId[]; throughGateway: boolean }[];
}
export interface SetupFile { alsore: number; selection: Selection; customMcp: McpItem[]; rules: Rule[] }
export interface Health { ok: boolean; tools: string[]; code: string | null; detail: string; seconds: number }
export interface UpdateItem { kind: "app" | "plugin" | "mcp"; id: string; name: string; current: string; latest: string }
export interface Updates { items: UpdateItem[]; errors: string[] }
export interface ChatMessage { role: "system" | "user" | "assistant"; content: string }

export interface VtReport {
  found: boolean;
  malicious: number;
  suspicious: number;
  total: number;
  label: string | null;
  kind: string | null;
  names: string[];
  tags: string[];
  firstSeen: number | null;
  lastAnalysis: number | null;
  engines: [string, string][];
  link: string;
}

export interface Prompt { id: string; title: string; text: string }

export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (import.meta.env.DEV && !isTauri()) {
    const { mock } = await import("./mock");
    return mock(command, args) as T;
  }
  return invoke<T>(command, args);
}

export interface Finding { id: string; severity: "high" | "medium" | "low"; attack: string[]; evidence: string[] }
export interface Behaviour {
  phase: string;
  elapsed: number;
  total: number;
  findings: Finding[];
  processes: { pid: number; ppid: number; depth: number; image: string; cmd: string; decoded: string | null; ended: boolean }[];
  connections: { process: string; target: string; port: number; udp: boolean }[];
  domains: string[];
  requests: { process: string; method: string; url: string; headers: string; body: string; size: number; ja3: string | null }[];
  files: { process: string; op: string; path: string }[];
  drops: { path: string; size: number; sha256: string; program: boolean; saved: boolean }[];
  registry: { process: string; delete: boolean; key: string; value: string; data: string }[];
  tls: { process: string; ja3: string; sni: string | null; completed: boolean }[];
  persistence: [string, string][];
  scripts: string[];
  notes: string[];
}
