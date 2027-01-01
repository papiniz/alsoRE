const vscode = acquireVsCodeApi();
const LANG = ["tr", "de", "ru"].includes(document.body.dataset.lang) ? document.body.dataset.lang : "en";
const T = {
  en: { overview: "Overview", agents: "Agents", tools: "MCP and skills", rules: "Rules", memory: "Memory", refresh: "Refresh", loading: "Loading", noApp: "Install and start the alsoRE desktop app once, then refresh.", quota: "Quota", used: "used", noData: "No data", saved: "tokens kept out of context (estimate)", ollama: "Ollama models", install: "Install plugin", remove: "Remove", installed: "Installed", search: "Search servers and skills", add: "Add", confirm: "Confirm", cancel: "Cancel", runs: "The agent will run:", skill: "Third-party instructions the agent will follow.", values: "Values (saved as plain text in the agent config)", manual: "Set up by hand", do: "Do", dont: "Do not", newRule: "What should the agents do or avoid?", apply: "Apply to files", applied: "files updated", noChange: "Files already match.", open: "Open", commands: "Commands", copied: "Copied", managed: "shared", detected: "Not found" },
  tr: { overview: "Özet", agents: "Agentlar", tools: "MCP ve skill", rules: "Kurallar", memory: "Hafıza", refresh: "Yenile", loading: "Yükleniyor", noApp: "alsoRE masaüstü uygulamasını kurup bir kez açın, sonra yenileyin.", quota: "Kota", used: "kullanıldı", noData: "Veri yok", saved: "token bağlama girmedi (tahmini)", ollama: "Ollama modelleri", install: "Eklentiyi kur", remove: "Kaldır", installed: "Kurulu", search: "Sunucu ve skill ara", add: "Ekle", confirm: "Onayla", cancel: "Vazgeç", runs: "Agent şunu çalıştıracak:", skill: "Agent'ın uyacağı üçüncü taraf talimatlar.", values: "Değerler (agent ayarına düz metin yazılır)", manual: "Elle kurulur", do: "Şunu yap", dont: "Şunu yapma", newRule: "Agentlar ne yapsın ya da ne yapmasın?", apply: "Dosyalara uygula", applied: "dosya güncellendi", noChange: "Dosyalar zaten uyumlu.", open: "Aç", commands: "Komutlar", copied: "Kopyalandı", managed: "ortak", detected: "Bulunamadı" },
  de: { overview: "Übersicht", agents: "Agenten", tools: "MCP und Skills", rules: "Regeln", memory: "Gedächtnis", refresh: "Aktualisieren", loading: "Wird geladen", noApp: "Installieren und starten Sie einmal die alsoRE-App, dann aktualisieren.", quota: "Kontingent", used: "verbraucht", noData: "Keine Daten", saved: "Tokens aus dem Kontext gehalten (Schätzung)", ollama: "Ollama-Modelle", install: "Plugin installieren", remove: "Entfernen", installed: "Installiert", search: "Server und Skills suchen", add: "Hinzufügen", confirm: "Bestätigen", cancel: "Abbrechen", runs: "Der Agent führt aus:", skill: "Anweisungen Dritter, die der Agent befolgt.", values: "Werte (im Klartext in der Agent-Konfiguration)", manual: "Von Hand einrichten", do: "Tun", dont: "Nicht tun", newRule: "Was sollen die Agenten tun oder lassen?", apply: "In Dateien schreiben", applied: "Dateien aktualisiert", noChange: "Dateien sind aktuell.", open: "Öffnen", commands: "Befehle", copied: "Kopiert", managed: "gemeinsam", detected: "Nicht gefunden" },
  ru: { overview: "Обзор", agents: "Агенты", tools: "MCP и навыки", rules: "Правила", memory: "Память", refresh: "Обновить", loading: "Загрузка", noApp: "Установите и один раз запустите приложение alsoRE, затем обновите.", quota: "Квота", used: "использовано", noData: "Нет данных", saved: "токенов не попало в контекст (оценка)", ollama: "Модели Ollama", install: "Установить плагин", remove: "Убрать", installed: "Установлено", search: "Поиск серверов и навыков", add: "Добавить", confirm: "Подтвердить", cancel: "Отмена", runs: "Агент будет запускать:", skill: "Сторонние инструкции, которым будет следовать агент.", values: "Значения (открытым текстом в конфигурации агента)", manual: "Настраивается вручную", do: "Делай", dont: "Не делай", newRule: "Что агентам делать или не делать?", apply: "Записать в файлы", applied: "файлов обновлено", noChange: "Файлы уже соответствуют.", open: "Открыть", commands: "Команды", copied: "Скопировано", managed: "общее", detected: "Не найден" },
}[LANG];

const AGENTS = { "claude-code": "Claude Code", codex: "Codex", opencode: "OpenCode", antigravity: "Antigravity", "antigravity-ide": "Antigravity IDE" };
const RULE_AGENTS = ["claude-code", "codex", "opencode", "antigravity"];

const pending = new Map();
let next = 0;
const call = (command, args) =>
  new Promise((resolve, reject) => {
    pending.set(++next, { resolve, reject });
    vscode.postMessage({ id: next, command, args });
  });
addEventListener("message", ({ data }) => {
  const waiting = pending.get(data.id);
  if (!waiting) return;
  pending.delete(data.id);
  data.ok ? waiting.resolve(data.data) : waiting.reject(new Error(data.data));
});

function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (key.startsWith("on")) node.addEventListener(key.slice(2), value);
    else if (key === "class") node.className = value;
    else if (value !== undefined && value !== false) node.setAttribute(key, value === true ? "" : value);
  }
  node.append(...children.filter((c) => c !== null && c !== undefined && c !== false));
  return node;
}

const state = { tab: "overview", overview: null, quota: [], pool: null, query: "", confirm: null, message: "", error: "" };
const root = document.getElementById("root");

const fail = (e) => {
  state.error = e.message === "no-app" ? T.noApp : e.message;
  render();
};

async function reload() {
  state.error = "";
  try {
    state.overview = await call("overview");
    render();
    state.quota = await call("quota");
    render();
  } catch (e) {
    fail(e);
  }
}

async function searchPool() {
  try {
    state.pool = await call("pool", { query: state.query });
    render();
  } catch (e) {
    fail(e);
  }
}

async function act(command, args, after = reload) {
  state.confirm = null;
  state.message = T.loading;
  state.error = "";
  render();
  try {
    const result = await call(command, args);
    const failed = [result].flat().find((r) => r && r.error);
    state.message = "";
    if (failed) state.error = failed.error;
    if (command === "rules-apply") state.message = result ? `${result} ${T.applied}` : T.noChange;
    await after();
    render();
  } catch (e) {
    state.message = "";
    fail(e);
  }
}

const card = (...children) => el("div", { class: "card" }, ...children);
const meter = (percent) =>
  el("div", { class: "meter" }, ...Array.from({ length: 20 }, (_, i) => el("i", { class: i < Math.round(percent / 5) ? (percent >= 80 ? "on high" : "on") : "" })));

const views = {
  overview() {
    const o = state.overview;
    const saved = Math.max(0, Math.round((o.stats.charsIn - o.stats.charsOut) / 4));
    return [
      ...state.quota.filter((q) => q.detected).map((q) =>
        card(
          el("h3", {}, `${AGENTS[q.agent]}`),
          ...(q.windows.length
            ? q.windows.flatMap((w) => [el("div", { class: "row" }, el("span", { class: "grow" }, w.label), el("span", {}, `${Math.round(w.usedPercent)}% ${T.used}`)), meter(w.usedPercent)])
            : [el("p", { class: "muted" }, q.tokens7d ? `7d: ${(q.tokens7d.input + q.tokens7d.output).toLocaleString(LANG)} token` : T.noData)]),
        ),
      ),
      card(el("h3", {}, saved.toLocaleString(LANG)), el("p", { class: "muted" }, T.saved)),
      o.ollama?.models?.length ? card(el("h3", {}, T.ollama), ...o.ollama.models.map((m) => el("p", {}, m.name))) : null,
    ];
  },

  agents() {
    return [
      ...state.overview.plugins.map((p) => {
        const info = state.overview.memory.agents.find((a) => a.agent === p.agent);
        return card(
          el("div", { class: "row" }, el("h3", { class: "grow" }, p.name), p.detected ? null : el("span", { class: "muted" }, T.detected)),
          el("p", { class: "muted" }, `MCP: ${info?.servers.join(", ") || "-"}`),
          el("p", { class: "muted" }, `Skill: ${info?.skills.length ?? 0}`),
          el("button", { class: p.installed ? "btn" : "btn primary", disabled: !p.detected && !p.installed, onclick: () => act(p.installed ? "plugin-remove" : "plugin-install", { agent: p.agent }) }, p.installed ? T.remove : T.install),
        );
      }),
      card(
        el("h3", {}, T.commands),
        el("div", { class: "chips" }, ...["/triage", "/analyze-func", "/strings", "/unpack-check", "/rename-pass", "/re-report"].map((c) =>
          el("button", { class: "chip", onclick: async () => { await call("copy", { text: `${c} ` }); state.message = T.copied; render(); } }, c))),
      ),
    ];
  },

  tools() {
    const detected = state.overview.plugins.filter((p) => p.detected).map((p) => p.agent);
    const input = el("input", { type: "text", placeholder: T.search, value: state.query, onchange: (e) => { state.query = e.target.value; searchPool(); } });
    if (!state.pool) {
      searchPool();
      return [input, el("p", { class: "muted" }, T.loading)];
    }
    const entry = (kind, item) =>
      card(
        el("h3", {}, item.name || item.id),
        el("p", { class: "muted" }, item.description[LANG] || item.description.en || ""),
        item.manual
          ? el("p", { class: "muted" }, T.manual)
          : el("div", { class: "chips" }, ...detected.map((agent) => {
              const on = item.installed.includes(agent);
              return el("button", {
                class: "chip",
                "aria-pressed": String(on),
                onclick: () => {
                  if (on) return act("pool-remove", { kind, id: item.id, agents: [agent] }, searchPool);
                  state.confirm = { kind, item, agent, values: {} };
                  render();
                },
              }, AGENTS[agent]);
            })),
        state.confirm?.item.id === item.id && state.confirm.kind === kind ? confirmBox() : null,
      );
    return [input, ...state.pool.mcp.map((i) => entry("mcp", i)), ...state.pool.skills.map((i) => entry("skill", i))];
  },

  rules() {
    const rules = state.overview.rules;
    const kind = el("select", {}, el("option", { value: "do" }, T.do), el("option", { value: "dont" }, T.dont));
    const text = el("textarea", { rows: 3, placeholder: T.newRule });
    const save = (next) => act("rules-apply", { rules: next });
    return [
      card(kind, text, el("div", { class: "row" }, el("span", { class: "grow" }), el("button", {
        class: "btn primary",
        onclick: () => {
          if (!text.value.trim()) return;
          save([...rules, { id: crypto.randomUUID(), kind: kind.value, text: text.value.trim(), agents: RULE_AGENTS }]);
        },
      }, T.apply))),
      ...rules.map((r) =>
        card(
          el("div", { class: "row" }, el("strong", {}, r.kind === "dont" ? T.dont : T.do), el("span", { class: "grow" }), el("button", { class: "btn", onclick: () => save(rules.filter((x) => x.id !== r.id)) }, T.remove)),
          el("p", {}, r.text),
          el("p", { class: "muted" }, r.agents.map((a) => AGENTS[a]).join(", ")),
        ),
      ),
    ];
  },

  memory() {
    return state.overview.memory.documents
      .filter((d) => d.exists)
      .map((d) =>
        card(
          el("div", { class: "row" },
            el("h3", { class: "grow" }, d.kind === "memory" ? d.title : `${AGENTS[d.agent]}: ${d.label}`),
            el("button", { class: "btn", onclick: () => call("open-file", { path: d.path }).catch(fail) }, T.open)),
          d.description || d.project ? el("p", { class: "muted" }, d.description || d.project) : null,
          ...d.items.slice(0, 8).map((i) =>
            el("div", { class: "item" },
              el("span", { class: "grow" }, i.text),
              i.managed
                ? el("em", { class: "muted" }, T.managed)
                : el("button", { class: "chip", title: T.remove, onclick: () => { state.confirm = { remove: { path: d.path, start: i.start, end: i.end, expected: i.text, replacement: null } }; render(); } }, "×"))),
          d.items.length > 8 ? el("p", { class: "muted" }, `+${d.items.length - 8}`) : null,
          state.confirm?.remove?.path === d.path
            ? el("div", { class: "card confirm" }, el("pre", {}, state.confirm.remove.expected),
                el("div", { class: "chips" },
                  el("button", { class: "btn primary", onclick: () => act("memory-edit", { edits: [state.confirm.remove] }) }, T.confirm),
                  el("button", { class: "btn", onclick: () => { state.confirm = null; render(); } }, T.cancel)))
            : null,
        ),
      );
  },
};

function confirmBox() {
  const { kind, item, agent, values } = state.confirm;
  const command = kind === "mcp" ? [item.command, ...item.args].join(" ") : item.remote ? `github.com/${item.remote.repo}/${item.remote.path}` : item.id;
  return el("div", { class: "card confirm" },
    el("p", {}, `${AGENTS[agent]}: ${kind === "mcp" ? T.runs : T.skill}`),
    el("pre", {}, command),
    item.ask?.length ? el("p", { class: "muted" }, T.values) : null,
    ...(item.ask ?? []).map((name) => el("input", { type: /KEY|TOKEN|SECRET/.test(name) ? "password" : "text", placeholder: name, value: values[name] ?? "", oninput: (e) => (values[name] = e.target.value) })),
    el("div", { class: "chips" },
      el("button", { class: "btn primary", onclick: () => act("pool-install", { kind, id: item.id, agents: [agent], values, throughGateway: true }, searchPool) }, T.add),
      el("button", { class: "btn", onclick: () => { state.confirm = null; render(); } }, T.cancel)),
  );
}

function render() {
  const scroll = document.documentElement.scrollTop;
  root.replaceChildren(
    el("div", { class: "head" }, el("img", { src: document.body.dataset.logo, alt: "" }), el("strong", {}, "alsoRE"), el("button", { class: "btn", onclick: () => { state.pool = null; reload(); } }, T.refresh)),
    el("div", { class: "tabs", role: "tablist" }, ...["overview", "agents", "tools", "rules", "memory"].map((tab) =>
      el("button", { role: "tab", "aria-selected": String(state.tab === tab), onclick: () => { state.tab = tab; state.confirm = null; state.message = ""; render(); } }, T[tab]))),
    state.error ? el("p", { class: "error" }, state.error) : "",
    state.message ? el("p", { class: "muted" }, state.message) : "",
    ...(state.overview ? views[state.tab]().filter(Boolean) : [el("p", { class: "muted" }, state.error ? "" : T.loading)]),
  );
  document.documentElement.scrollTop = scroll;
}

render();
reload();
