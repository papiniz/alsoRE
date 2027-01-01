import { execFileSync } from "node:child_process";
import { writeFileSync } from "node:fs";

const head = (repo) => execFileSync("git", ["ls-remote", `https://github.com/${repo}`, "HEAD"], { encoding: "utf8" }).split(/\s+/)[0];
const plugins = [];
const add = (id, host, name, repo, install, en, tr, note) =>
  plugins.push({ id, host, name, repo, ...install, description: { en, tr }, ...(note && { note: { en: note[0], tr: note[1] } }) });

const asset = (pattern, extra = {}) => ({ mode: "asset", asset: pattern, ...extra });
const source = (repo, paths) => ({ mode: "source", commit: head(repo), paths });
const guide = { mode: "guide" };

add("scyllahide", "x64dbg", "ScyllaHide", "x64dbg/ScyllaHide", asset("^ScyllaHide_.*\\.zip$"),
  "Hides the debugger from user mode anti-debug checks.", "Debugger'ı kullanıcı modu anti-debug kontrollerinden gizler.");
add("x64dbg-mcp-plugin", "x64dbg", "x64dbg MCP plugin", "bromoket/x64dbg_mcp", asset("^x64dbg_mcp\\.dp(32|64)$"),
  "Required by the x64dbg MCP server.", "x64dbg MCP sunucusu için gerekli.");
add("xanalyzer", "x64dbg", "xAnalyzer", "ThunderCls/xAnalyzer", asset("^xAnalyzer\\.dp(32|64)$", { extra: "^apis_def\\.zip$" }),
  "Names API parameters and adds comments during analysis.", "Analizde API parametrelerini adlandırır ve yorum ekler.");
add("checksec", "x64dbg", "checksec", "klks/checksec", asset("^Checksec.*\\.zip$"),
  "Shows ASLR, DEP, CFG and signing per module.", "Modül bazında ASLR, DEP, CFG ve imza durumunu gösterir.");
add("x64dbgpy", "x64dbg", "x64dbgpy", "x64dbg/x64dbgpy", asset("^x64dbgpy_.*\\.zip$"),
  "Python 2 scripting for x64dbg.", "x64dbg için Python 2 betikleri.");
add("titanhide", "x64dbg", "TitanHide", "mrexodia/TitanHide", asset("^TitanHide-.*\\.zip$"),
  "Hides the debugger from the kernel side.", "Debugger'ı çekirdek tarafında gizler.",
  ["Only the x64dbg plugin is copied. The kernel driver needs test signing and must be set up by hand, inside a virtual machine.",
   "Yalnızca x64dbg eklentisi kopyalanır. Çekirdek sürücüsü test imzalama gerektirir ve sanal makinede elle kurulmalıdır."]);
add("multiasm", "x64dbg", "Multiline Ultimate Assembler", "m417z/Multiline-Ultimate-Assembler", guide,
  "Write and assemble multiline code in the debugger.", "Debugger içinde çok satırlı assembly yazma.");
add("swissarmyknife", "x64dbg", "SwissArmyKnife", "Nukem9/SwissArmyKnife", guide,
  "Signature making and map file import.", "İmza üretme ve map dosyası içe aktarma.");
add("ret-sync-x64dbg", "x64dbg", "ret-sync", "bootleg/ret-sync", guide,
  "Keeps the debugger and the disassembler in step.", "Debugger ile disassembler'ı eşzamanlı tutar.");
add("slothbp", "x64dbg", "SlothBP", "x64dbg/slothbp", guide,
  "Collaborative breakpoint manager.", "Ortak breakpoint yöneticisi.");

add("hrtng", "ida", "hrtng", "KasperskyLab/hrtng", asset("^hrtng-ida{IDA}\\.zip$"),
  "Decompiler helpers: deobfuscation, structures, strings.", "Decompiler yardımcıları: deobfuscation, yapılar, dizgeler.");
add("classinformer", "ida", "ClassInformer", "kweatherman/IDA_ClassInformer_PlugIn", asset("^IDA_ClassInformer_.*\\.zip$"),
  "Recovers C++ classes from RTTI.", "RTTI'den C++ sınıflarını çıkarır.");
add("codexplorer", "ida", "HexRaysCodeXplorer", "REhints/HexRaysCodeXplorer", asset("^HexRaysCodeXplorer64\\.dll$"),
  "Navigate and reconstruct types in decompiled C++.", "Decompile edilmiş C++ içinde gezinme ve tip kurma.");
add("sigmaker", "ida", "SigMaker", "mahmoudimus/ida-sigmaker", asset("^sigmaker\\.py$"),
  "Create byte signatures that survive updates.", "Güncellemelere dayanıklı bayt imzaları üretir.");
add("patching", "ida", "Patching", "gaasedelen/patching", asset("^patching_win32\\.zip$"),
  "Patch binaries interactively.", "İkili dosyaları etkileşimli yamalama.");
add("keypatch", "ida", "Keypatch", "keystone-engine/keypatch", source("keystone-engine/keypatch", ["keypatch.py"]),
  "Assembler based patching with Keystone.", "Keystone ile assembler tabanlı yamalama.",
  ["Needs the keystone-engine Python package.", "keystone-engine Python paketi gerekir."]);
add("findcrypt", "ida", "FindCrypt (YARA)", "polymorf/findcrypt-yara", source("polymorf/findcrypt-yara", ["findcrypt3.py", "findcrypt3.rules"]),
  "Find cryptographic constants.", "Kriptografi sabitlerini bulur.",
  ["Needs the yara-python package.", "yara-python paketi gerekir."]);
add("lazyida", "ida", "LazyIDA", "L4ys/LazyIDA", source("L4ys/LazyIDA", ["LazyIDA.py"]),
  "Shortcuts for copying, converting and scanning.", "Kopyalama, dönüştürme ve tarama kısayolları.");
add("gepetto", "ida", "Gepetto", "JusticeRage/Gepetto", source("JusticeRage/Gepetto", ["gepetto.py", "gepetto"]),
  "Ask a language model about decompiled functions.", "Decompile edilmiş fonksiyonları dil modeline sorma.",
  ["Needs its Python requirements and an API key or local model.", "Python bağımlılıkları ve API anahtarı ya da yerel model gerekir."]);
add("lighthouse", "ida", "Lighthouse", "gaasedelen/lighthouse", source("gaasedelen/lighthouse", ["plugins/lighthouse_plugin.py", "plugins/lighthouse"]),
  "Explore code coverage inside IDA.", "IDA içinde kod kapsama analizi.");
add("tenet", "ida", "Tenet", "gaasedelen/tenet", source("gaasedelen/tenet", ["plugins/tenet_plugin.py", "plugins/tenet"]),
  "Step back and forth through execution traces.", "Çalışma izlerinde ileri geri gezinme.");
add("abyss", "ida", "abyss", "patois/abyss", source("patois/abyss", ["abyss.py", "abyss_filters"]),
  "Post-processing filters for decompiler output.", "Decompiler çıktısı için son işlem filtreleri.");
add("flare-ida", "ida", "FLARE plugins", "mandiant/flare-ida", source("mandiant/flare-ida", ["plugins"]),
  "Stack strings, shellcode hashes and structure typing.", "Yığın dizgeleri, shellcode hash'leri ve yapı tipleme.");
add("ifl", "ida", "IFL", "hasherezade/ida_ifl", source("hasherezade/ida_ifl", ["ifl.py"]),
  "Interactive function list with cross reference counts.", "Referans sayılı etkileşimli fonksiyon listesi.");
add("diaphora", "ida", "Diaphora", "joxeankoret/diaphora", guide, "Binary diffing.", "İkili karşılaştırma.");
add("efixplorer", "ida", "efiXplorer", "binarly-io/efiXplorer", guide, "UEFI firmware analysis.", "UEFI firmware analizi.");
add("d810", "ida", "D-810 ng", "w00tzenheimer/d810-ng", guide, "Remove obfuscation at microcode level.", "Mikrokod düzeyinde obfuscation temizleme.");
add("decomp2dbg", "ida", "decomp2dbg", "mahaloz/decomp2dbg", guide, "Decompiler symbols inside GDB.", "Decompiler sembollerini GDB'ye taşır.");
add("karta", "ida", "Karta", "CheckPointSW/Karta", guide, "Match open source code inside binaries.", "İkililerde açık kaynak kodu eşleştirme.");
add("virtuailor", "ida", "Virtuailor", "0xgalz/Virtuailor", guide, "Resolve virtual calls at runtime.", "Sanal çağrıları çalışma anında çözme.");
add("yagi", "ida", "Yagi", "airbus-cert/Yagi", guide, "Ghidra's decompiler inside IDA.", "IDA içinde Ghidra decompiler'ı.");

add("golang-analyzer", "ghidra", "Golang Analyzer", "mooncat-greenpy/Ghidra_GolangAnalyzerExtension", asset("^ghidra_{GHIDRA}_PUBLIC_.*\\.zip$"),
  "Recovers Go function names and types.", "Go fonksiyon adlarını ve tiplerini kurtarır.");
add("emotionengine", "ghidra", "EmotionEngine", "chaoticgd/ghidra-emotionengine-reloaded", asset("^ghidra_{GHIDRA}_PUBLIC_.*\\.zip$"),
  "PlayStation 2 processor support.", "PlayStation 2 işlemci desteği.");
add("bindiffhelper", "ghidra", "BinDiffHelper", "ubfx/BinDiffHelper", asset("^ghidra_{GHIDRA}_PUBLIC_.*\\.zip$"),
  "BinDiff comparisons from Ghidra.", "Ghidra içinden BinDiff karşılaştırması.");
add("allegrex", "ghidra", "Allegrex", "kotcrab/ghidra-allegrex", asset("^ghidra_{GHIDRA}_PUBLIC_.*\\.zip$"),
  "PSP processor support.", "PSP işlemci desteği.");
add("firmware-utils", "ghidra", "Firmware utilities", "al3xtjames/ghidra-firmware-utils", asset("^ghidra_{GHIDRA}_PUBLIC_.*\\.zip$"),
  "Load PCI option ROMs, UEFI and flash images.", "PCI option ROM, UEFI ve flash imajı yükleme.");
add("wasm", "ghidra", "WebAssembly", "nneonneo/ghidra-wasm-plugin", asset("^ghidra_{GHIDRA}_PUBLIC_.*\\.zip$"),
  "WebAssembly loader and decompiler support.", "WebAssembly yükleyici ve decompiler desteği.");
add("switch-loader", "ghidra", "Switch Loader", "Adubbz/Ghidra-Switch-Loader", asset("^SwitchLoader-.*Ghidra_{GHIDRA}\\.zip$"),
  "Load Nintendo Switch executables.", "Nintendo Switch çalıştırılabilirlerini yükleme.");
add("ghidrathon", "ghidra", "Ghidrathon", "mandiant/Ghidrathon", guide, "Python 3 scripting in Ghidra.", "Ghidra'da Python 3 betikleri.");
add("ghidra-mcp-ext", "ghidra", "GhidraMCP extension", "LaurieWired/GhidraMCP", guide, "Required by the GhidraMCP server.", "GhidraMCP sunucusu için gerekli.");
add("binexport", "ghidra", "BinExport", "google/binexport", guide, "Export for BinDiff.", "BinDiff için dışa aktarma.");
add("cpp-class-analyzer", "ghidra", "C++ Class Analyzer", "astrelsky/Ghidra-Cpp-Class-Analyzer", guide, "Recover C++ class hierarchies.", "C++ sınıf hiyerarşisini çıkarma.");
add("jni-analyzer", "ghidra", "JNI Analyzer", "ayrx/JNIAnalyzer", guide, "Apply JNI types to Android libraries.", "Android kütüphanelerine JNI tipleri uygulama.");
add("rz-ghidra", "cutter", "rz-ghidra", "rizinorg/rz-ghidra", guide, "Ghidra decompiler for Rizin (bundled with Cutter).", "Rizin için Ghidra decompiler'ı (Cutter ile gelir).");
add("jsdec", "cutter", "jsdec", "rizinorg/jsdec", guide, "Lightweight decompiler for Rizin.", "Rizin için hafif decompiler.");
add("x64dbgcutter", "cutter", "x64dbgcutter", "yossizap/x64dbgcutter", guide, "Sync Cutter with x64dbg.", "Cutter'ı x64dbg ile eşitleme.");

const text = async (url) => {
  const response = await fetch(url, { headers: { "user-agent": "alsoRE-catalog" }, redirect: "follow" });
  if (!response.ok) throw new Error(`${response.status} ${url}`);
  return response.text();
};
const json = async (url) => JSON.parse(await text(url));

async function each(items, width, work) {
  const queue = [...items];
  await Promise.all(Array.from({ length: width }, async () => {
    while (queue.length) await work(queue.shift());
  }));
}

const clean = (s, n = 240) => {
  const flat = String(s ?? "").replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim();
  return flat.length > n ? `${flat.slice(0, n - 3).trimEnd()}...` : flat;
};
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 60);
const repoOf = (url) => /github\.com\/([\w.-]+\/[\w.-]+?)(?:\.git)?(?:[/#?]|$)/i.exec(url ?? "")?.[1];

const ids = new Set(plugins.map((p) => p.id));
const taken = new Set(plugins.map((p) => `${p.host}|${p.repo?.toLowerCase()}`));
const counts = { curated: plugins.length };

function push(entry, source) {
  if (!entry.description.en) return;
  let id = slug(`${entry.host}-${entry.name}`);
  for (let n = 2; ids.has(id); n++) id = slug(`${entry.host}-${entry.name}-${n}`);
  ids.add(id);
  plugins.push({ id, ...entry });
  counts[source] = (counts[source] ?? 0) + 1;
}

const byVersion = (a, b) => a.localeCompare(b, undefined, { numeric: true });

for (const plugin of (await json("https://raw.githubusercontent.com/HexRaysSA/plugin-repository/v1/plugin-repository.json")).plugins) {
  const repo = repoOf(plugin.host);
  if (!repo || taken.has(`ida|${repo.toLowerCase()}`)) continue;
  for (const version of Object.keys(plugin.versions).sort(byVersion).reverse()) {
    const release = plugin.versions[version].find((r) => {
      const platforms = r.metadata.plugin.platforms ?? [];
      return !platforms.length || platforms.includes("windows-x86_64");
    });
    if (!release) continue;
    const meta = release.metadata.plugin;
    const python = meta.pythonDependencies ?? [];
    push({
      host: "ida", name: meta.name, repo, mode: "archive", version,
      url: release.url, sha256: release.sha256, ida: meta.idaVersions ?? "",
      category: meta.categories?.[0] ?? "",
      description: { en: clean(meta.description) },
      ...(python.length && { note: { en: `Needs Python packages: ${python.join(", ")}`, tr: `Python paketleri gerekir: ${python.join(", ")}` } }),
    }, "hex-rays");
    break;
  }
}

for (const p of await json("https://raw.githubusercontent.com/Vector35/community-plugins/master/plugins.json")) {
  const repo = repoOf(p.packageUrl) ?? repoOf(p.projectUrl);
  if (!p.packageUrl?.startsWith("https://") || p.view_only || !/^[\w.-]+$/.test(p.path ?? "")) continue;
  const needsPython = String(p.dependencies?.pip?.join?.(", ") ?? "");
  push({
    host: "binja", name: p.name, repo, mode: "binja", url: p.packageUrl, folder: p.path,
    version: String(p.version ?? ""), category: Array.isArray(p.type) ? p.type[0] : "",
    description: { en: clean(p.description) },
    ...(needsPython && { note: { en: `Needs Python packages: ${needsPython}`, tr: `Python paketleri gerekir: ${needsPython}` } }),
  }, "binary-ninja");
}

const store = await text("https://portswigger.net/bappstore");
const decode = (s) => s.replace(/&amp;/g, "&").replace(/&#39;|&apos;/g, "'").replace(/&quot;/g, '"').replace(/&lt;/g, "<").replace(/&gt;/g, ">");
for (const m of store.matchAll(/href="\/bappstore\/([0-9a-f]{32})">([^<]+)<\/a>[\s\S]*?<p>([\s\S]*?)<\/p>/g)) {
  push({
    host: "burp", name: decode(m[2]).trim(), mode: "bapp",
    url: `https://portswigger.net/bappstore/bapps/download/${m[1]}`,
    homepage: `https://portswigger.net/bappstore/${m[1]}`,
    description: { en: clean(decode(m[3])) },
  }, "burp");
}

const imhex = "WerWolv/ImHex-Patterns";
const imhexCommit = head(imhex);
const tree = await json(`https://api.github.com/repos/${imhex}/git/trees/${imhexCommit}?recursive=1`);
await each(tree.tree.filter((f) => f.path.startsWith("patterns/") && f.path.endsWith(".hexpat")), 12, async (file) => {
  const source = await text(`https://raw.githubusercontent.com/${imhex}/${imhexCommit}/${file.path.split("/").map(encodeURIComponent).join("/")}`);
  const name = file.path.slice("patterns/".length, -".hexpat".length);
  const about = /#pragma\s+description\s+(.+)/.exec(source)?.[1] ?? `Binary pattern for ${name} files`;
  push({
    host: "imhex", name, repo: imhex, mode: "imhex", commit: imhexCommit, paths: [file.path],
    description: { en: clean(about) },
  }, "imhex");
});

const wiki = await text("https://raw.githubusercontent.com/wiki/x64dbg/x64dbg/Plugins.md");
const listed = new Map();
let section = "";
for (const line of wiki.split(/\r?\n/)) {
  if (line.startsWith("## ")) section = line.slice(3).trim();
  if (/template|example|debugging/i.test(section)) continue;
  const repo = repoOf(/https:\/\/github\.com\/[^\s)\]]+/.exec(line)?.[0]);
  if (!repo || listed.has(repo.toLowerCase()) || taken.has(`x64dbg|${repo.toLowerCase()}`) || repo.startsWith("x64dbg/wiki")) continue;
  const about = line.replace(/^\s*[-*]\s*/, "").replace(/\[([^\]]+)\]\([^)]+\)/g, "$1").replace(/https?:\/\/\S+/g, "").replace(/^[^:\u2013-]{0,60}[:\u2013-]\s*/, "");
  listed.set(repo.toLowerCase(), { repo, about: clean(about) });
}
await each([...listed.values()], 8, async ({ repo, about }) => {
  const latest = await fetch(`https://github.com/${repo}/releases/latest`, { redirect: "manual" });
  if (latest.status === 404) return;
  const tag = latest.headers.get("location")?.split("/releases/tag/")[1];
  let installable = false;
  if (tag) {
    const page = await text(`https://github.com/${repo}/releases/expanded_assets/${tag}`);
    installable = /releases\/download\/[^"]+\.(dp32|dp64|zip)"/i.test(page);
  }
  const name = repo.split("/")[1];
  push({
    host: "x64dbg", name, repo,
    ...(installable ? { mode: "asset", asset: "(?i)\\.(dp32|dp64|zip)$" } : { mode: "guide" }),
    description: { en: about || `${name} for x64dbg` },
  }, "x64dbg-wiki");
});

plugins.sort((a, b) => Number(!a.description.tr) - Number(!b.description.tr) || a.host.localeCompare(b.host) || a.name.localeCompare(b.name));
writeFileSync("catalog/plugins.json", "[\n" + plugins.map((p) => JSON.stringify(p)).join(",\n") + "\n]\n");
console.log(`${plugins.length} plugins, ${plugins.filter((p) => p.mode !== "guide").length} installable`, counts);
