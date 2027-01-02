import type { Behaviour, TriageReport } from "./api";

export function reportMarkdown(r: TriageReport, strings = 300): string {
  const flat = (s: string) => s.replace(/[\r\n`]+/g, " ");
  const lines = [
    `# ${flat(r.name)}`,
    "",
    `- Format: ${r.format} ${r.arch}${r.dotnet ? " .NET" : ""}`,
    `- Size: ${r.size} bytes`,
    `- MD5: ${r.md5}`,
    `- SHA-1: ${r.sha1}`,
    `- SHA-256: ${r.sha256}`,
    `- Entropy: ${r.entropy.toFixed(2)}`,
    `- Packer: ${r.packer.names.join(", ") || "none found"} (${r.packer.source})`,
    `- Protections: ${r.protections.map(([n, on]) => `${n}=${on ? "yes" : "no"}`).join(", ")}`,
    "",
    "## Sections",
    ...r.sections.map((s) => `- ${flat(s.name)} ${s.flags} virtual=${s.virtualSize} raw=${s.rawSize} entropy=${s.entropy.toFixed(2)}`),
    "",
    "## Behaviour suggested by imports",
    ...Object.entries(r.capabilities).map(([code, names]) => `- ${code}: ${names.map(flat).join(", ")}`),
    "",
    "## Libraries",
    ...r.imports.map((l) => `- ${flat(l.name)} (${l.functions.length})`),
    "",
    "## Notable strings",
    ...r.strings.filter((s) => s.kind !== "plain").slice(0, strings).map((s) => `- [${s.kind}] ${flat(s.value)}`),
  ];
  return lines.join("\n") + "\n";
}

export function indicators(b: Behaviour): string {
  const found = new Set<string>([
    ...b.domains,
    ...b.requests.map((r) => r.url),
    ...b.connections.filter((c) => /^[\d.:a-f]+$/i.test(c.target)).map((c) => `${c.target}:${c.port}`),
    ...b.drops.map((d) => d.sha256),
    ...b.drops.map((d) => d.path),
    ...b.tls.map((row) => `ja3:${row.ja3}`),
  ]);
  return [...found].join("\n");
}

export function behaviourMarkdown(name: string, b: Behaviour): string {
  const flat = (s: string) => s.replace(/[\r\n`]+/g, " ");
  const block = (s: string) => ["```", s.replace(/```/g, "~~~"), "```"].join("\n");
  const lines = [`# ${flat(name)}: behaviour in Windows Sandbox`, "", "## Important"];
  for (const f of b.findings) {
    lines.push(`### [${f.severity}] ${f.id} ${f.attack.join(" ")}`, ...f.evidence.map((e) => `- ${flat(e)}`));
  }
  lines.push("", "## Processes", ...b.processes.map((p) => `${"  ".repeat(p.depth)}- ${flat(p.image)} (${p.pid}): ${flat(p.cmd)}`));
  lines.push("", "## Sent to the network");
  for (const r of b.requests) lines.push(`### ${flat(r.method)} ${flat(r.url)}${r.ja3 ? ` (JA3 ${r.ja3})` : ""} (${r.size} bytes)`, block(`${r.headers}\n${r.body}`.trim()));
  lines.push(
    "",
    "## TLS handshakes",
    ...b.tls.map((row) => `- ${flat(row.sni ?? "(no name)")} JA3 ${row.ja3} ${row.completed ? "" : "(not completed)"} ${flat(row.process)}`),
  );
  lines.push("", "## Connections", ...b.connections.map((c) => `- ${flat(c.target)}:${c.port} ${c.udp ? "UDP" : "TCP"} ${flat(c.process)}`));
  lines.push("", "## Dropped files", ...b.drops.map((d) => `- ${flat(d.path)} ${d.size} bytes ${d.sha256}${d.program ? " (program)" : ""}`));
  lines.push("", "## File changes", ...b.files.map((f) => `- ${f.op} ${flat(f.path)}`));
  lines.push("", "## Starts by itself", ...b.persistence.map(([place, entry]) => `- ${flat(place)}: ${flat(entry)}`));
  lines.push("", "## Registry writes", ...b.registry.map((r) => `- ${flat(r.key)}\\${flat(r.value)} = ${flat(r.data)}`));
  return lines.join("\n") + "\n";
}
