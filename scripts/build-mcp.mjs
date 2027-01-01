import { writeFileSync } from "node:fs";

const SERVERS = [
  ["ida-mcp", "IDA MCP (Hex-Rays)", "reversing", "cmd", ["uv", "run", "--directory", "{IDA_MCP_DIR}", "--no-dev", "ida-mcp", "stdio"],
    { home: "https://github.com/HexRaysSA/ida-mcp", license: "Hex-Rays", version: "plugin", requires: ["IDA Pro", "uv", "ida-mcp plugin"] },
    "Official Hex-Rays server: decompile, cross references, types, symbols.", "Hex-Rays'in resmi sunucusu: decompile, xref, tip ve sembol işlemleri."],
  ["ida-pro-mcp", "IDA Pro MCP", "reversing", "cmd", ["uvx", "--from", "git+https://github.com/mrexodia/ida-pro-mcp@127f4da7aaad8a5eceee98b28a82f7387d22cb4f", "idalib-mcp", "--stdio"],
    { home: "https://github.com/mrexodia/ida-pro-mcp", license: "MIT", version: "127f4da", requires: ["IDA Pro 8.3+", "uv", "git"] },
    "Headless IDA analysis through idalib.", "idalib ile arayüzsüz IDA analizi."],
  ["pyghidra-mcp", "PyGhidra MCP", "reversing", "pypi", "pyghidra-mcp",
    { args: ["--transport", "stdio"], env: { GHIDRA_INSTALL_DIR: "{GHIDRA_INSTALL_DIR}" }, cacheable: true, requires: ["Ghidra", "JDK 21", "uv"], home: "https://github.com/clearbluejar/pyghidra-mcp" },
    "Headless Ghidra analysis across several binaries.", "Birden çok dosyada arayüzsüz Ghidra analizi."],
  ["ghidra-mcp", "GhidraMCP (LaurieWired)", "reversing", "git", ["git+https://github.com/LaurieWired/GhidraMCP", "ghidra-mcp", "--ghidra-server", "http://127.0.0.1:8080/"],
    { license: "Apache-2.0", requires: ["Ghidra", "GhidraMCP extension", "uv", "git"] },
    "Drives a running Ghidra through its extension.", "Eklentisi üzerinden çalışan Ghidra'yı yönetir."],
  ["rea", "REA", "reversing", "npm", "rea-agents", { args: ["mcp"], home: "https://github.com/morluto/rea" },
    "Binaries, apps, web and runtimes in one server.", "İkili, uygulama, web ve çalışma zamanı analizi tek sunucuda."],
  ["radare2-mcp", "radare2 MCP", "reversing", "cmd", ["r2pm", "-r", "r2mcp"],
    { home: "https://github.com/radareorg/radare2-mcp", license: "MIT", version: "r2pm", requires: ["radare2", "r2mcp"], cacheable: true },
    "Lightweight static analysis with radare2.", "radare2 ile hafif statik analiz."],
  ["binary-ninja-mcp", "Binary Ninja MCP", "reversing", "npm", "binary-ninja-mcp",
    { args: ["--host", "localhost", "--port", "9009"], home: "https://github.com/fosdickio/binary_ninja_mcp", requires: ["Binary Ninja", "plugin"] },
    "Analysis inside a running Binary Ninja.", "Çalışan Binary Ninja içinde analiz."],
  ["binaryninja-headless", "Binary Ninja (headless)", "reversing", "pypi", "binaryninja-mcp", { requires: ["Binary Ninja licence"] },
    "Binary Ninja analysis without the GUI.", "Arayüzsüz Binary Ninja analizi."],
  ["jadx-ai", "JADX AI MCP", "mobile", "manual", "https://github.com/zinja-coder/jadx-ai-mcp", { license: "Apache-2.0" },
    "Android decompiling with jadx; install its jadx plugin first.", "jadx ile Android decompile; önce jadx eklentisi kurulur."],
  ["apktool-mcp", "APKTool MCP", "mobile", "manual", "https://github.com/zinja-coder/apktool-mcp-server", { license: "Apache-2.0" },
    "Unpack and rebuild APKs with apktool.", "apktool ile APK açma ve yeniden paketleme."],
  ["x64dbg-mcp", "x64dbg MCP", "debugging", "npm", "x64dbg-mcp-server",
    { home: "https://github.com/bromoket/x64dbg_mcp", requires: ["x64dbg", "x64dbg_mcp plugin", "Node.js"] },
    "Drives a live x64dbg session.", "Çalışan x64dbg oturumunu yönetir."],
  ["windbg-mcp", "WinDbg MCP", "debugging", "pypi", "mcp-windbg", { requires: ["WinDbg or CDB", "uv"] },
    "Crash dump and remote debugging with WinDbg.", "WinDbg ile çökme dökümü ve uzak hata ayıklama."],
  ["frida-mcp", "Frida MCP", "debugging", "pypi", "frida-mcp", { requires: ["Frida", "uv"] },
    "Dynamic instrumentation with Frida.", "Frida ile dinamik enstrümantasyon."],
  ["gdb-mcp", "GDB MCP", "debugging", "pypi", "gdb-mcp", { requires: ["GDB", "uv"] },
    "Drive GDB sessions.", "GDB oturumlarını yönetme."],
  ["wireshark-mcp", "Wireshark MCP", "network", "pypi", "wireshark-mcp", { requires: ["Wireshark (tshark)", "uv"] },
    "Packet capture analysis with tshark.", "tshark ile paket yakalama analizi."],
  ["burp-mcp", "Burp Suite MCP", "web", "manual", "https://github.com/PortSwigger/mcp-server", {},
    "PortSwigger's extension exposing Burp to agents.", "PortSwigger'ın Burp'ü agentlara açan eklentisi."],
  ["nmap-mcp", "Nmap MCP", "network", "npm", "mcp-nmap-server", { requires: ["Nmap", "Node.js"] },
    "Network scans. Only scan systems you may test.", "Ağ taraması. Yalnızca izinli sistemleri tarayın."],
  ["virustotal-mcp", "VirusTotal MCP", "threat", "npm", "@burtthecoder/mcp-virustotal", { ask: ["VIRUSTOTAL_API_KEY"] },
    "File, URL and domain reputation lookups.", "Dosya, URL ve alan adı itibar sorguları."],
  ["shodan-mcp", "Shodan MCP", "threat", "npm", "@burtthecoder/mcp-shodan", { ask: ["SHODAN_API_KEY"] },
    "Internet exposure and host lookups.", "İnternete açık servis ve ana makine sorguları."],
  ["dnstwist-mcp", "DNSTwist MCP", "threat", "npm", "@burtthecoder/mcp-dnstwist", { requires: ["Docker"] },
    "Find look-alike domains.", "Benzer görünümlü alan adlarını bulma."],
  ["semgrep-mcp", "Semgrep MCP", "security", "pypi", "semgrep-mcp", { requires: ["uv"] },
    "Static analysis of source code.", "Kaynak kodda statik analiz."],

  ["playwright", "Playwright", "web", "npm", "@playwright/mcp", {}, "Browser automation from Microsoft.", "Microsoft'un tarayıcı otomasyonu."],
  ["chrome-devtools", "Chrome DevTools", "web", "npm", "chrome-devtools-mcp", {}, "Inspect and debug a live Chrome.", "Çalışan Chrome'u inceleme ve hata ayıklama."],
  ["puppeteer", "Puppeteer", "web", "npm", "puppeteer-mcp-server", {}, "Headless Chrome scripting.", "Arayüzsüz Chrome betikleme."],
  ["fetch", "Fetch", "web", "pypi", "mcp-server-fetch", {}, "Fetch a page as readable text.", "Sayfayı okunur metin olarak alma."],
  ["firecrawl", "Firecrawl", "web", "npm", "firecrawl-mcp", { ask: ["FIRECRAWL_API_KEY"] }, "Crawl and extract websites.", "Site tarama ve veri çıkarma."],
  ["brave-search", "Brave Search", "search", "npm", "@brave/brave-search-mcp-server", { ask: ["BRAVE_API_KEY"] }, "Web search through Brave.", "Brave ile web araması."],
  ["exa", "Exa", "search", "npm", "exa-mcp-server", { ask: ["EXA_API_KEY"] }, "Search built for agents.", "Agentlar için arama."],
  ["tavily", "Tavily", "search", "npm", "tavily-mcp", { ask: ["TAVILY_API_KEY"] }, "Web research and extraction.", "Web araştırması ve içerik çıkarma."],
  ["perplexity", "Perplexity", "search", "npm", "@perplexity-ai/mcp-server", { ask: ["PERPLEXITY_API_KEY"] }, "Answers with sources.", "Kaynaklı yanıtlar."],
  ["duckduckgo", "DuckDuckGo", "search", "pypi", "duckduckgo-mcp-server", {}, "Search without an API key.", "Anahtarsız web araması."],
  ["arxiv", "arXiv", "search", "pypi", "arxiv-mcp-server", {}, "Find and read papers.", "Makale bulma ve okuma."],
  ["context7", "Context7", "dev", "npm", "@upstash/context7-mcp", {}, "Current library documentation.", "Güncel kütüphane dokümantasyonu."],

  ["filesystem", "Filesystem", "core", "npm", "@modelcontextprotocol/server-filesystem", { args: ["{FOLDER}"], ask: ["FOLDER"] },
    "Read and write inside one folder you choose.", "Seçtiğiniz klasörde okuma ve yazma."],
  ["git", "Git", "core", "pypi", "mcp-server-git", {}, "Read and search repositories.", "Depo okuma ve arama."],
  ["memory", "Memory graph", "core", "npm", "@modelcontextprotocol/server-memory", {}, "Persistent knowledge graph.", "Kalıcı bilgi grafiği."],
  ["sequential-thinking", "Sequential thinking", "core", "npm", "@modelcontextprotocol/server-sequential-thinking", {}, "Step by step reasoning aid.", "Adım adım akıl yürütme yardımcısı."],
  ["time", "Time", "core", "pypi", "mcp-server-time", {}, "Time and time zone conversion.", "Saat ve saat dilimi dönüşümü."],
  ["everything", "Everything (test)", "core", "npm", "@modelcontextprotocol/server-everything", {}, "Reference server for testing clients.", "İstemci denemek için referans sunucu."],
  ["desktop-commander", "Desktop Commander", "core", "npm", "@wonderwhy-er/desktop-commander", {}, "Terminal and file control.", "Terminal ve dosya denetimi."],
  ["shell", "Shell", "core", "pypi", "mcp-server-shell", {}, "Run shell commands. Gives the agent full access.", "Kabuk komutu çalıştırır. Agent'a tam erişim verir."],
  ["mcp-remote", "Remote bridge", "core", "npm", "mcp-remote", { args: ["{URL}"], ask: ["URL"] }, "Connect a stdio client to a remote server.", "Uzak sunucuya stdio köprüsü."],
  ["markitdown", "MarkItDown", "core", "pypi", "markitdown-mcp", {}, "Convert documents to Markdown.", "Belgeleri Markdown'a çevirme."],

  ["azure-devops", "Azure DevOps", "dev", "npm", "@azure-devops/mcp", { args: ["{ORGANIZATION}"], ask: ["ORGANIZATION"] }, "Work items, repositories and pipelines.", "İş öğeleri, depolar ve boru hatları."],
  ["sentry", "Sentry", "dev", "npm", "@sentry/mcp-server", { ask: ["SENTRY_ACCESS_TOKEN"] }, "Errors and traces.", "Hata ve izleme kayıtları."],
  ["next-devtools", "Next.js devtools", "dev", "npm", "next-devtools-mcp", {}, "Inspect Next.js apps.", "Next.js uygulamalarını inceleme."],
  ["shadcn", "shadcn/ui", "dev", "npm", "shadcn", { args: ["mcp"] }, "Browse and add UI components.", "Arayüz bileşeni bulma ve ekleme."],
  ["magic", "21st Magic", "dev", "npm", "@21st-dev/magic", { ask: ["API_KEY"] }, "Generate UI components.", "Arayüz bileşeni üretme."],
  ["chart", "Charts", "dev", "npm", "@antv/mcp-server-chart", {}, "Draw charts from data.", "Veriden grafik çizme."],
  ["atlassian", "Atlassian", "productivity", "pypi", "mcp-atlassian", {}, "Jira and Confluence.", "Jira ve Confluence."],
  ["notion", "Notion", "productivity", "npm", "@notionhq/notion-mcp-server", { ask: ["NOTION_TOKEN"] }, "Pages and databases.", "Sayfa ve veritabanları."],
  ["obsidian", "Obsidian", "productivity", "npm", "mcp-obsidian", { args: ["{VAULT}"], ask: ["VAULT"] }, "Read an Obsidian vault.", "Obsidian kasasını okuma."],
  ["hubspot", "HubSpot", "productivity", "npm", "@hubspot/mcp-server", { ask: ["PRIVATE_APP_ACCESS_TOKEN"] }, "CRM records.", "CRM kayıtları."],
  ["stripe", "Stripe", "productivity", "npm", "@stripe/mcp", { args: ["--tools=all"], ask: ["STRIPE_SECRET_KEY"] }, "Payments API. Use a test key.", "Ödeme API'si. Test anahtarı kullanın."],

  ["supabase", "Supabase", "data", "npm", "@supabase/mcp-server-supabase", { args: ["--read-only"], ask: ["SUPABASE_ACCESS_TOKEN"] }, "Projects and database, read only.", "Proje ve veritabanı, salt okunur."],
  ["mongodb", "MongoDB", "data", "npm", "mongodb-mcp-server", { args: ["--readOnly"], ask: ["MDB_MCP_CONNECTION_STRING"] }, "Query MongoDB, read only.", "MongoDB sorgulama, salt okunur."],
  ["elasticsearch", "Elasticsearch", "data", "npm", "@elastic/mcp-server-elasticsearch", { ask: ["ES_URL", "ES_API_KEY"] }, "Search indices.", "Dizinlerde arama."],
  ["sqlite", "SQLite", "data", "pypi", "mcp-server-sqlite", { args: ["--db-path", "{DATABASE}"], ask: ["DATABASE"] }, "Query a SQLite file.", "SQLite dosyası sorgulama."],

  ["docker", "Docker", "cloud", "pypi", "mcp-server-docker", { requires: ["Docker"] }, "Manage containers.", "Konteyner yönetimi."],
  ["kubernetes", "Kubernetes", "cloud", "npm", "mcp-server-kubernetes", { requires: ["kubectl"] }, "Inspect and manage clusters.", "Küme inceleme ve yönetimi."],
  ["azure", "Azure", "cloud", "npm", "@azure/mcp", { args: ["server", "start"] }, "Azure resources.", "Azure kaynakları."],
  ["aws-core", "AWS", "cloud", "pypi", "awslabs.core-mcp-server", {}, "AWS Labs core server.", "AWS Labs temel sunucusu."],
  ["cloudflare", "Cloudflare", "cloud", "npm", "@cloudflare/mcp-server-cloudflare", {}, "Workers and account resources.", "Worker ve hesap kaynakları."],
  ["heroku", "Heroku", "cloud", "npm", "@heroku/mcp-server", { ask: ["HEROKU_API_KEY"] }, "Apps and add-ons.", "Uygulama ve eklentiler."],

  ["figma", "Figma", "creative", "npm", "figma-developer-mcp", { args: ["--stdio"], ask: ["FIGMA_API_KEY"] }, "Read Figma designs.", "Figma tasarımlarını okuma."],
  ["blender", "Blender", "creative", "pypi", "blender-mcp", { requires: ["Blender", "add-on"] }, "Model and script in Blender.", "Blender'da modelleme ve betik."],
  ["godot", "Godot", "creative", "npm", "@coding-solo/godot-mcp", { requires: ["Godot"] }, "Run and debug Godot projects.", "Godot projelerini çalıştırma ve hata ayıklama."],
  ["unity", "Unity", "creative", "pypi", "mcpforunityserver", { command: "mcp-for-unity", args: ["--transport", "stdio"], requires: ["Unity", "MCP for Unity package"] },
    "Control the Unity editor.", "Unity düzenleyicisini yönetme."],
];

async function registry(runner, name) {
  const url = runner === "npm" ? `https://registry.npmjs.org/${name.replace("/", "%2F")}/latest` : `https://pypi.org/pypi/${name}/json`;
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${name}: ${response.status}`);
  const data = await response.json();
  const info = runner === "npm" ? data : data.info;
  const license = String(info.license_expression || info.license || "").split("\n")[0].slice(0, 24);
  return { version: info.version, license: license || "see repository", home: info.homepage || info.home_page };
}

const repoPage = (name, runner) => (runner === "npm" ? `https://www.npmjs.com/package/${name}` : `https://pypi.org/project/${name}/`);

const out = [];
const failed = [];
for (const [id, name, category, runner, target, options, en, tr] of SERVERS) {
  const item = { id, name, category, description: { en, tr }, command: "", args: [] };
  try {
    if (runner === "manual") {
      Object.assign(item, { manual: true, homepage: target, license: options.license ?? "see repository", version: "manual" });
    } else if (runner === "cmd") {
      Object.assign(item, { command: target[0], args: target.slice(1), homepage: options.home, license: options.license, version: options.version });
    } else if (runner === "git") {
      Object.assign(item, { command: "uvx", args: ["--from", ...target], homepage: target[0].replace("git+", ""), license: options.license, version: "main" });
    } else {
      const meta = await registry(runner, target);
      const extra = options.args ?? [];
      Object.assign(item, runner === "npm"
        ? { command: "cmd", args: ["/c", "npx", "-y", `${target}@${meta.version}`, ...extra] }
        : { command: "uvx", args: options.command ? ["--from", `${target}==${meta.version}`, options.command, ...extra] : [`${target}==${meta.version}`, ...extra] });
      Object.assign(item, { version: meta.version, license: options.license ?? meta.license, homepage: options.home ?? repoPage(target, runner) });
    }
  } catch (error) {
    failed.push(`${id} (${error.message})`);
    continue;
  }
  const env = { ...(options.env ?? {}) };
  for (const key of options.ask ?? []) if (!item.args.some((a) => a.includes(`{${key}}`))) env[key] = `{${key}}`;
  if (Object.keys(env).length) item.env = env;
  if (options.ask) item.ask = options.ask;
  item.requires = options.requires ?? (runner === "npm" ? ["Node.js"] : runner === "pypi" ? ["uv"] : []);
  if (options.cacheable) item.cacheable = true;
  out.push(item);
}
writeFileSync("catalog/mcp.json", "[\n" + out.map((i) => JSON.stringify(i)).join(",\n") + "\n]\n");
console.log(`${out.length} servers; failed: ${failed.join(", ") || "none"}`);
