import { ArrowSquareOut, BookOpen, ArrowsClockwise, FolderPlus, Plus, Trash } from "@phosphor-icons/react";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useDeferredValue, useEffect, useState, type FormEvent } from "react";
import { agentNames, allAgents, call, type AgentId, type AgentInfo, type Health, type McpItem, type Outcome, type Pool as PoolData, type SkillItem } from "../api";
import { useApp, useLoad } from "../context";
import { locales, type Key } from "../i18n";
import { Button, Categories, Chip, Loaded, Logo, Modal, Page, SearchBox, Skeleton, Tabs, Warning } from "../ui";

const emptyServer = { id: "", name: "", command: "", args: "", env: "" };
const PAGE = 48;
type Tab = "mcp" | "skills" | "registry";

const category = (t: (k: Key) => string, c: string) => {
  const key = `cat.${c}`;
  return key in locales.en ? t(key as Key) : c;
};

const githubOwner = (url: string) => /^https:\/\/github\.com\/([\w.-]+)/.exec(url)?.[1] ?? null;

function AddServer({ onClose, onAdded }: { onClose: () => void; onAdded: () => void }) {
  const { t, notify, explain } = useApp();
  const [form, setForm] = useState(emptyServer);
  const field = (key: keyof typeof emptyServer, label: string, multiline = false) => (
    <label className="field">
      {label}
      {multiline ? (
        <textarea rows={3} value={form[key]} onChange={(e) => setForm({ ...form, [key]: e.target.value })} spellCheck={false} />
      ) : (
        <input value={form[key]} onChange={(e) => setForm({ ...form, [key]: e.target.value })} spellCheck={false} />
      )}
    </label>
  );
  const lines = (s: string) => s.split("\n").map((l) => l.trim()).filter(Boolean);
  const add = async () => {
    const env = Object.fromEntries(
      lines(form.env).filter((l) => l.includes("=")).map((l) => [l.slice(0, l.indexOf("=")), l.slice(l.indexOf("=") + 1)]),
    );
    try {
      await call("pool_add_mcp", {
        item: { id: form.id.trim(), name: form.name.trim() || form.id.trim(), command: form.command.trim(), args: lines(form.args), env },
      });
      onAdded();
      onClose();
    } catch (e) {
      notify(explain(e), true);
    }
  };
  return (
    <Modal title={t("pool.addServer")} onClose={onClose} footer={<Button variant="primary" onClick={() => void add()}>{t("common.add")}</Button>}>
      {field("id", t("pool.id"))}
      {field("name", t("pool.name"))}
      {field("command", t("pool.command"))}
      {field("args", t("pool.args"), true)}
      {field("env", t("pool.env"), true)}
    </Modal>
  );
}

const commandLine = (m: McpItem) =>
  [m.command, ...m.args].join(" ") + Object.entries(m.env ?? {}).map(([k, v]) => `\n${k}=${v}`).join("");

function Registry({ inPool, onAdded }: { inPool: Set<string>; onAdded: () => void }) {
  const { t, confirm, notify, explain } = useApp();
  const [query, setQuery] = useState("reverse engineering");
  const [results, setResults] = useState<McpItem[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const search = async () => {
    setLoading(true);
    setError(null);
    try {
      setResults(await call<McpItem[]>("registry_search", { query }));
    } catch (e) {
      setError(explain(e));
    } finally {
      setLoading(false);
    }
  };
  useEffect(() => {
    void search();
  }, []);

  const add = async (item: McpItem) => {
    if (!(await confirm({ title: t("pool.addToPool"), body: t("pool.confirmInstallBody"), command: commandLine(item), action: t("pool.addToPool") }))) return;
    try {
      await call("pool_add_mcp", { item });
      notify(t("pool.added"));
      onAdded();
    } catch (e) {
      notify(explain(e), true);
    }
  };

  return (
    <>
      <p className="muted note">{t("pool.registryLead")}</p>
      <form className="toolbar" onSubmit={(e: FormEvent) => { e.preventDefault(); void search(); }}>
        <SearchBox className="grow" value={query} onChange={setQuery} placeholder={t("pool.registryPlaceholder")} />
        <button type="submit" className="button primary" disabled={loading}>{t("common.search")}</button>
      </form>
      {error && <Warning>{error}</Warning>}
      {loading && <Skeleton />}
      {!loading && results?.length === 0 && <p className="empty muted">{t("store.empty")}</p>}
      {!loading && (
        <div className="grid">
          {results?.map((m, i) => (
            <article className="card" key={m.id} style={{ "--i": Math.min(i, 24) } as React.CSSProperties}>
              <header>
                <Logo name={m.name} account={githubOwner(m.homepage)} />
                <div><h3>{m.name}</h3><span className="muted mono">{m.version}</span></div>
              </header>
              <p>{m.description.en}</p>
              {!m.manual && <code className="command-line">{[m.command, ...m.args].join(" ")}</code>}
              <footer>
                {m.manual && <span className="tag">{t("pool.manual")}</span>}
                <span className="grow" />
                <Button variant="quiet" aria-label={`${t("common.open")}: ${m.name}`} title={t("common.open")} onClick={() => void openUrl(m.homepage)}><ArrowSquareOut size={17} /></Button>
                {!m.manual && (
                  <Button variant="primary" icon={<Plus size={15} />} disabled={inPool.has(m.id)} onClick={() => void add(m)}>{t("pool.addToPool")}</Button>
                )}
              </footer>
            </article>
          ))}
        </div>
      )}
    </>
  );
}

export default function Pool() {
  const { t, lang, confirm, notify, explain, finished } = useApp();
  const pool = useLoad<PoolData>("pool_list", undefined, [finished]);
  const agents = useLoad<AgentInfo[]>("agents_list");
  const [tab, setTab] = useState<Tab>("mcp");
  const [query, setQuery] = useState("");
  const [chosen, setChosen] = useState("all");
  const [onlyInstalled, setOnlyInstalled] = useState(false);
  const [limit, setLimit] = useState(PAGE);
  const [gateway, setGateway] = useState(true);
  const [adding, setAdding] = useState(false);
  const [working, setWorking] = useState<string | null>(null);
  const [health, setHealth] = useState<Record<string, Health | "running">>({});
  const [reading, setReading] = useState<{ skill: SkillItem; text: string | null } | null>(null);
  const search = useDeferredValue(query.trim().toLowerCase());

  useEffect(() => setLimit(PAGE), [tab, chosen, search, onlyInstalled]);

  const targets = allAgents.filter((id) => agents.data?.find((a) => a.id === id)?.installed);

  const report = (outcomes: Outcome[] | null) => {
    const failed = outcomes?.filter((o) => o.error) ?? [];
    if (failed.length) notify(failed.map((o) => `${agentNames[o.agent]}: ${explain(o.error)}`).join("\n"), true);
    else notify(t("pool.done"));
  };

  const toggle = async (kind: "mcp" | "skill", item: McpItem | SkillItem, agent: AgentId) => {
    const name = "name" in item ? item.name : item.id;
    const installed = item.installed.includes(agent);
    let values: Record<string, string> = {};
    if (!installed) {
      const server = kind === "mcp" ? (item as McpItem) : null;
      const skill = kind === "skill" ? (item as SkillItem) : null;
      const answer = await confirm({
        title: t("pool.confirmInstall", { name, agent: agentNames[agent] }),
        body: server ? (
          t("pool.confirmInstallBody")
        ) : (
          <>
            <p>{t("pool.confirmSkill")}</p>
            {skill?.remote && <Warning>{t("pool.thirdParty")}</Warning>}
          </>
        ),
        command: server ? commandLine(server) : skill?.remote ? `github.com/${skill.remote.repo}/tree/${skill.remote.commit.slice(0, 7)}/${skill.remote.path}` : undefined,
        fields: server?.ask,
        action: t("common.add"),
      });
      if (!answer) return;
      values = answer;
    }
    setWorking(`${item.id}:${agent}`);
    try {
      const args = { kind, id: item.id, agents: [agent] };
      report(await call<Outcome[]>(installed ? "pool_remove" : "pool_install", installed ? args : { ...args, throughGateway: gateway, values }));
    } catch (e) {
      notify(explain(e), true);
    }
    setWorking(null);
    await pool.reload();
  };

  const remove = async (kind: "mcp" | "skill", id: string) => {
    if (!(await confirm({ title: t("common.delete"), body: t("pool.confirmDelete", { name: id }), action: t("common.delete") }))) return;
    await call("pool_delete", { kind, id }).catch((e) => notify(explain(e), true));
    await pool.reload();
  };

  const addSkill = async () => {
    const folder = await open({ directory: true });
    if (!folder) return;
    await call("pool_add_skill", { folder }).catch((e) => notify(explain(e), true));
    await pool.reload();
  };

  const updateCatalog = async () => {
    try {
      await call("catalog_update");
      notify(t("pool.updated"));
      await pool.reload();
    } catch (e) {
      notify(String(e).includes("not-configured") ? t("settings.notConfigured") : explain(e), true);
    }
  };

  const read = async (skill: SkillItem) => {
    setReading({ skill, text: null });
    try {
      setReading({ skill, text: await call<string>("skill_preview", { id: skill.id }) });
    } catch (e) {
      setReading({ skill, text: explain(e) });
    }
  };

  const test = async (server: McpItem) => {
    const answer = await confirm({
      title: `${t("health.test")}: ${server.name}`,
      body: t("health.confirm"),
      command: commandLine(server),
      fields: server.ask,
      action: t("health.test"),
    });
    if (!answer) return;
    setHealth((h) => ({ ...h, [server.id]: "running" }));
    try {
      const result = await call<Health>("mcp_test", { id: server.id, values: answer });
      setHealth((h) => ({ ...h, [server.id]: result }));
    } catch (e) {
      setHealth((h) => ({ ...h, [server.id]: { ok: false, tools: [], code: "failed", detail: explain(e), seconds: 0 } }));
    }
  };

  const healthLine = (id: string) => {
    const result = health[id];
    if (!result) return null;
    if (result === "running") return <p className="muted small">{t("health.testing")}</p>;
    if (result.ok) return <p className="small" title={result.tools.join(", ")}>{t("health.ok", { n: result.tools.length, s: result.seconds })}</p>;
    return <pre className="log">{t(`health.${result.code ?? "failed"}` as Key, { detail: result.detail })}</pre>;
  };

  const chips = (kind: "mcp" | "skill", item: McpItem | SkillItem, blocked = false) => (
    <div className="chips">
      {targets.map((id) => (
        <Chip key={id} on={item.installed.includes(id)} data-busy={working === `${item.id}:${id}`} disabled={working !== null || (blocked && !item.installed.includes(id))} onClick={() => void toggle(kind, item, id)}>
          {agentNames[id]}
        </Chip>
      ))}
    </div>
  );

  const source: (McpItem | SkillItem)[] = (tab === "skills" ? pool.data?.skills : pool.data?.mcp) ?? [];
  const text = (i: McpItem | SkillItem) =>
    `${i.id} ${"name" in i ? i.name : ""} ${i.description[lang] ?? ""} ${i.description.en ?? ""} ${"remote" in i ? (i.remote?.repo ?? "") : ""}`.toLowerCase();
  const matching = source.filter((i) => (!search || search.split(/\s+/).every((w) => text(i).includes(w))) && (!onlyInstalled || i.installed.length > 0));
  const counts = new Map<string, number>();
  for (const i of matching) counts.set(i.category || "custom", (counts.get(i.category || "custom") ?? 0) + 1);
  const filtered = matching
    .filter((i) => chosen === "all" || (i.category || "custom") === chosen)
    .sort((a, b) => Number(b.installed.length > 0) - Number(a.installed.length > 0) || Number("remote" in a && !!a.remote) - Number("remote" in b && !!b.remote));
  const shown = filtered.slice(0, limit);

  return (
    <Page
      title={t("nav.pool")}
      lead={t("pool.lead")}
      actions={tab !== "registry" ? <SearchBox className="wide" value={query} onChange={setQuery} placeholder={t("common.search")} /> : undefined}
    >
      <div className="toolbar">
        <Tabs
          value={tab}
          onChange={(v) => { setTab(v); setChosen("all"); }}
          options={[["mcp", `${t("pool.servers")} (${pool.data?.mcp.length ?? 0})`], ["skills", `${t("pool.skills")} (${pool.data?.skills.length ?? 0})`], ["registry", t("pool.registry")]]}
        />
        <span className="grow" />
        {tab === "mcp" && (
          <>
            <Button icon={<ArrowsClockwise size={15} />} onClick={() => void updateCatalog()}>{t("pool.update")}</Button>
            <Button icon={<Plus size={15} />} onClick={() => setAdding(true)}>{t("pool.addServer")}</Button>
          </>
        )}
        {tab === "skills" && <Button icon={<FolderPlus size={15} />} onClick={() => void addSkill()}>{t("pool.addSkill")}</Button>}
      </div>

      {tab === "registry" ? (
        <Registry inPool={new Set(pool.data?.mcp.map((m) => m.id))} onAdded={() => void pool.reload()} />
      ) : (
        <>
          <div className="toolbar">
            {tab === "mcp" && (
              <label className="check">
                <input type="checkbox" checked={gateway} onChange={(e) => setGateway(e.target.checked)} />
                {t("pool.gateway")}
              </label>
            )}
            <label className="check">
              <input type="checkbox" checked={onlyInstalled} onChange={(e) => setOnlyInstalled(e.target.checked)} />
              {t("pool.installedOnly")}
            </label>
          </div>
          {tab === "mcp" && gateway && <p className="muted note">{t("pool.gatewayNote")}</p>}

          <Loaded {...pool} ready={!!pool.data}>
            <div className="browse">
              <Categories
                value={chosen}
                onChange={setChosen}
                options={[["all", t("cat.all"), matching.length], ...[...counts].sort((a, b) => b[1] - a[1]).map(([c, n]) => [c, category(t, c), n] as [string, string, number])]}
              />
              <div>
                <div className="grid" key={`${tab}:${chosen}`}>
                  {shown.map((item, i) => {
                    const server = "command" in item ? item : null;
                    const skill = "remote" in item ? (item as SkillItem) : null;
                    const name = server ? server.name : item.id;
                    return (
                      <article className="card" key={item.id} data-on={item.installed.length > 0} style={{ "--i": Math.min(i % PAGE, 24) } as React.CSSProperties}>
                        <header>
                          <Logo name={name} account={server ? githubOwner(server.homepage) : (skill?.remote?.repo.split("/")[0] ?? null)} />
                          <div>
                            <h3>{name}</h3>
                            <span className="muted">
                              {category(t, item.category || "custom")}
                              {skill?.remote && `, ${skill.remote.repo}`}
                              {server?.version && `, ${server.version}`}
                            </span>
                          </div>
                        </header>
                        <p>{item.description[lang] ?? item.description.en}</p>
                        {server && (server.requires.length > 0 || server.license) && (
                          <p className="muted small">
                            {[server.requires.length > 0 && t("pool.requires", { list: server.requires.join(", ") }), server.license && t("pool.license", { license: server.license })].filter(Boolean).join(". ")}
                          </p>
                        )}
                        {skill?.remote && <p className="muted small">{t("pool.license", { license: skill.remote.license })}</p>}
                        {server?.missing && <Warning>{t("pool.missing", { name: server.missing })}</Warning>}
                        {server && healthLine(server.id)}
                        <footer>
                          {server?.manual ? (
                            <Button onClick={() => void openUrl(server.homepage)}>{t("tool.guide")}</Button>
                          ) : (
                            chips(server ? "mcp" : "skill", item, !!server?.missing)
                          )}
                          <span className="grow" />
                          {server?.throughGateway && <span className="tag">{t("pool.viaGateway")}</span>}
                          {server && !server.manual && (
                            <Button variant="quiet" disabled={health[server.id] === "running"} onClick={() => void test(server)}>{t("health.test")}</Button>
                          )}
                          {skill && (
                            <Button variant="quiet" aria-label={`${t("pool.preview")}: ${name}`} title={t("pool.preview")} onClick={() => void read(skill)}><BookOpen size={17} /></Button>
                          )}
                          {server?.homepage && !server.manual && (
                            <Button variant="quiet" aria-label={`${t("common.open")}: ${name}`} title={t("common.open")} onClick={() => void openUrl(server.homepage)}><ArrowSquareOut size={17} /></Button>
                          )}
                          {item.custom && (
                            <Button variant="quiet" aria-label={`${t("common.delete")}: ${name}`} onClick={() => void remove(server ? "mcp" : "skill", item.id)}><Trash size={16} /></Button>
                          )}
                        </footer>
                      </article>
                    );
                  })}
                </div>
                {filtered.length > limit && (
                  <div className="more">
                    <span className="muted">{t("pool.showing", { shown: shown.length, total: filtered.length })}</span>
                    <Button onClick={() => setLimit(limit + PAGE)}>{t("store.showMore")}</Button>
                  </div>
                )}
                {filtered.length === 0 && <p className="empty muted">{t("store.empty")}</p>}
              </div>
            </div>
          </Loaded>
        </>
      )}

      {adding && <AddServer onClose={() => setAdding(false)} onAdded={() => void pool.reload()} />}
      {reading && (
        <Modal wide title={reading.skill.id} onClose={() => setReading(null)}>
          {reading.skill.remote && <Warning>{t("pool.thirdParty")}</Warning>}
          {reading.text === null ? <p className="muted">{t("common.loading")}</p> : <pre className="command preview">{reading.text}</pre>}
        </Modal>
      )}
    </Page>
  );
}
