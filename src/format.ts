export function bytes(n: number): string {
  if (!n) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.min(units.length - 1, Math.floor(Math.log(n) / Math.log(1024)));
  const value = n / 1024 ** i;
  return `${value.toFixed(i < 2 || value >= 100 ? 0 : 1)} ${units[i]}`;
}

export const compact = (n: number, lang: string): string =>
  new Intl.NumberFormat(lang, { notation: "compact", maximumFractionDigits: 1 }).format(n);

export function relative(unix: number, lang: string, now = Date.now() / 1000): string {
  const diff = unix - now;
  const format = new Intl.RelativeTimeFormat(lang, { numeric: "auto" });
  const abs = Math.abs(diff);
  if (abs < 3600) return format.format(Math.round(diff / 60), "minute");
  if (abs < 2 * 86400) return format.format(Math.round(diff / 3600), "hour");
  return format.format(Math.round(diff / 86400), "day");
}

export type Fit = "gpu" | "ram" | "none";

export function fit(size: number, vram: number | null, ram: number): Fit {
  const needed = size * 1.2;
  if (vram && needed <= vram) return "gpu";
  return needed <= ram * 0.85 ? "ram" : "none";
}

export function readPrompts(name: string, content: string): { title: string; text: string }[] {
  const stem = name.replace(/\.[^.]+$/, "");
  const text = content.replace(/^\uFEFF/, "").trim();
  if (!name.toLowerCase().endsWith(".json")) return text ? [{ title: stem, text }] : [];
  const parsed: unknown = JSON.parse(text);
  return (Array.isArray(parsed) ? parsed : [parsed]).flatMap((entry, i) => {
    const item = (typeof entry === "string" ? { text: entry } : entry) as { title?: unknown; name?: unknown; text?: unknown; prompt?: unknown } | null;
    const body = item?.text ?? item?.prompt;
    if (typeof body !== "string" || !body.trim()) return [];
    const title = item?.title ?? item?.name;
    return [{ title: typeof title === "string" && title.trim() ? title.trim() : `${stem} ${i + 1}`, text: body.trim() }];
  });
}

export function fillPrompt(text: string, values: { file: string; hash: string; report: string } | null): string {
  if (!values) return text;
  const names: Record<string, string> = { file: values.file, dosya: values.file, hash: values.hash, report: values.report, rapor: values.report };
  return text.replace(/\{(\w+)\}/g, (whole, name) => names[name] ?? whole);
}

export interface DiffLine {
  kind: " " | "+" | "-";
  text: string;
}

export function diffLines(before: string, after: string): DiffLine[] {
  const a = before ? before.replace(/\r\n/g, "\n").split("\n") : [];
  const b = after ? after.replace(/\r\n/g, "\n").split("\n") : [];
  let head = 0;
  while (head < a.length && head < b.length && a[head] === b[head]) head++;
  let tail = 0;
  while (tail < a.length - head && tail < b.length - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
  const x = a.slice(head, a.length - tail);
  const y = b.slice(head, b.length - tail);
  const out: DiffLine[] = a.slice(Math.max(0, head - 2), head).map((text) => ({ kind: " ", text }));
  if (x.length * y.length > 4_000_000) {
    out.push(...x.map((text) => ({ kind: "-" as const, text })), ...y.map((text) => ({ kind: "+" as const, text })));
  } else {
    const table = Array.from({ length: x.length + 1 }, () => new Uint32Array(y.length + 1));
    for (let i = x.length - 1; i >= 0; i--)
      for (let j = y.length - 1; j >= 0; j--)
        table[i][j] = x[i] === y[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1]);
    let i = 0;
    let j = 0;
    while (i < x.length || j < y.length) {
      if (i < x.length && j < y.length && x[i] === y[j]) {
        out.push({ kind: " ", text: x[i] });
        i++;
        j++;
      } else if (i < x.length && (j >= y.length || table[i + 1][j] >= table[i][j + 1])) {
        out.push({ kind: "-", text: x[i++] });
      } else {
        out.push({ kind: "+", text: y[j++] });
      }
    }
  }
  out.push(...a.slice(a.length - tail, a.length - tail + 2).map((text) => ({ kind: " " as const, text })));
  return out;
}
