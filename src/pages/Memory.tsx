import { ArrowCounterClockwise, CopySimple, FileText, PencilSimple, Plus, Trash } from "@phosphor-icons/react";
import { useEffect, useState } from "react";
import { agentNames, call, type AgentId, type Backup, type Change, type Item, type MemoryDocument, type MemoryOverview, type Rule } from "../api";
import { useApp, useLoad } from "../context";
import { bytes, diffLines, relative } from "../format";
import { Button, Categories, Chip, Loaded, Logo, Modal, Page, Row, SearchBox, Tabs, Warning } from "../ui";

const ruleAgents: AgentId[] = ["claude-code", "codex", "opencode", "antigravity", "freepi", "freepi-desktop"];
const accounts: Record<AgentId, string> = {
  "claude-code": "anthropics",
  codex: "openai",
  opencode: "anomalyco",
  antigravity: "google-antigravity",
  "antigravity-ide": "google-antigravity",
  freepi: "freepi",
  "freepi-desktop": "freepi",
};
type Tab = "current" | "rules" | "files" | "history";

const keyOf = (d: MemoryDocument, i: Item) => `${d.path}:${i.start}:${i.end}`;
const newRule = (kind: Rule["kind"], text: string, agents: AgentId[]): Rule => ({ id: crypto.randomUUID(), kind, text, agents });

function Current({ data, reload, openFile }: { data: MemoryOverview; reload: () => void; openFile: (path: string) => void }) {
  const { t, lang, confirm, notify, explain } = useApp();
  const [agent, setAgent] = useState<string>("all");
  const [query, setQuery] = useState("");
  const [checked, setChecked] = useState<string[]>([]);
  const [editing, setEditing] = useState<{ doc: MemoryDocument; item: Item; text: string } | null>(null);
  const [skillsOf, setSkillsOf] = useState<AgentId | null>(null);

  const search = query.trim().toLowerCase();
  const documents = data.documents
    .filter((d) => d.exists && (agent === "all" || d.agent === agent))
    .map((d) => ({
      ...d,
      items: d.items.filter((i) => !search || `${i.text} ${i.section} ${d.title} ${d.description}`.toLowerCase().includes(search)),
    }))
    .filter((d) => d.items.length > 0 || (!search && d.kind === "memory"));
  const rules = documents.filter((d) => d.kind === "rules");
  const memories = documents.filter((d) => d.kind === "memory").sort((a, b) => b.modified - a.modified);
  const projects = [...new Set(memories.map((m) => m.project ?? ""))];

  const apply = async (edits: unknown[]) => {
    try {
      await call("memory_edit", { edits });
      notify(t("memory.saved"));
    } catch (e) {
      notify(explain(e), true);
    }
    setChecked([]);
    setEditing(null);
    reload();
  };

  const edit = (d: MemoryDocument, i: Item, replacement: string | null) => ({
    path: d.path,
    start: i.start,
    end: i.end,
    expected: i.text,
    replacement,
  });

  const selected = () =>
    data.documents.flatMap((d) => d.items.filter((i) => checked.includes(keyOf(d, i))).map((i) => ({ d, i })));

  const removeSelected = async () => {
    const list = selected();
    const yes = await confirm({
      title: t("common.delete"),
      body: t("memory.confirmItems", { n: list.length }),
      command: list.map((x) => x.i.text.split("\n")[0]).join("\n"),
      action: t("common.delete"),
    });
    if (yes) await apply(list.map((x) => edit(x.d, x.i, null)));
  };

  const share = async (texts: string[]) => {
    try {
      const stored = await call<Rule[]>("rules_get");
      const added = texts.filter((x) => !stored.some((r) => r.text === x)).map((x) => newRule("do", x, [...ruleAgents]));
      await call("rules_save", { rules: [...stored, ...added] });
      notify(t("memory.copied"));
    } catch (e) {
      notify(explain(e), true);
    }
    setChecked([]);
  };

  const itemRow = (d: MemoryDocument, i: Item) => {
    const key = keyOf(d, i);
    return (
      <li key={key} className="item" data-checked={checked.includes(key)}>
        <input
          type="checkbox"
          aria-label={i.text}
          disabled={i.managed}
          checked={checked.includes(key)}
          onChange={(e) => setChecked(e.target.checked ? [...checked, key] : checked.filter((k) => k !== key))}
        />
        <div className={i.text.startsWith("```") ? "mono" : ""}>
          {i.text}
          {i.managed && <span className="tag on">{t("memory.managed")}</span>}
        </div>
        <span className="item-actions">
          {!i.managed && (
            <>
              <button type="button" className="icon-button" title={t("memory.edit")} aria-label={t("memory.edit")} onClick={() => setEditing({ doc: d, item: i, text: i.text })}><PencilSimple size={16} /></button>
              <button type="button" className="icon-button" title={t("memory.copyToShared")} aria-label={t("memory.copyToShared")} onClick={() => void share([i.text])}><CopySimple size={16} /></button>
              <button type="button" className="icon-button" title={t("common.delete")} aria-label={t("common.delete")} onClick={() => void apply([edit(d, i, null)])}><Trash size={16} /></button>
            </>
          )}
        </span>
      </li>
    );
  };

  const documentBlock = (d: MemoryDocument) => {
    const sections = [...new Set(d.items.map((i) => i.section))];
    return (
      <details className="document" key={d.path} open={d.kind === "rules" || !!search}>
        <summary>
          <FileText size={18} weight="duotone" aria-hidden />
          <span className="document-title">
            <strong>{d.kind === "memory" ? d.title : `${agentNames[d.agent]}: ${d.label}`}</strong>
            <span className="muted">{d.description || d.path}</span>
          </span>
          <span className="muted small">{t("memory.itemsCount", { n: d.items.length })}, {bytes(d.size)}, {relative(d.modified, lang)}</span>
          <Button variant="quiet" onClick={(e) => { e.preventDefault(); openFile(d.path); }}>{t("memory.openFile")}</Button>
        </summary>
        {sections.map((section) => (
          <div key={section}>
            {section && <h4>{section}</h4>}
            <ul>{d.items.filter((i) => i.section === section).map((i) => itemRow(d, i))}</ul>
          </div>
        ))}
      </details>
    );
  };

  return (
    <>
      <div className="agent-cards">
        {data.agents.filter((a) => a.detected && !(a.agent === "antigravity-ide" && data.agents.some((b) => b.agent === "antigravity" && b.detected))).map((a, n) => {
          const mine = data.documents.filter((d) => d.exists && (d.agent === a.agent || (a.agent === "antigravity-ide" && d.agent === "antigravity")));
          const count = (kind: string) => mine.filter((d) => d.kind === kind);
          return (
            <article className="card" key={a.agent} style={{ "--i": n } as React.CSSProperties}>
              <header>
                <Logo name={agentNames[a.agent]} account={accounts[a.agent]} size={36} />
                <h3>{a.agent === "antigravity" ? "Antigravity / IDE" : agentNames[a.agent]}</h3>
              </header>
              <dl className="listing">
                <div><dt>{t("memory.instructions")}</dt><dd>{count("rules").reduce((s, d) => s + d.items.length, 0)}</dd></div>
                <div><dt>{t("memory.memories")}</dt><dd>{count("memory").length}</dd></div>
                <div>
                  <dt>{t("memory.servers")}</dt>
                  <dd title={a.servers.join(", ")}>{a.servers.length ? a.servers.slice(0, 3).join(", ") + (a.servers.length > 3 ? ` +${a.servers.length - 3}` : "") : t("memory.none")}</dd>
                </div>
                <div>
                  <dt>{t("pool.skills")}</dt>
                  <dd>
                    {a.skills.length ? <button type="button" className="link" onClick={() => setSkillsOf(a.agent)}>{t("memory.skillsCount", { n: a.skills.length })}</button> : t("memory.none")}
                  </dd>
                </div>
              </dl>
            </article>
          );
        })}
      </div>

      <div className="toolbar">
        <SearchBox className="grow" value={query} onChange={setQuery} placeholder={t("memory.searchAll")} />
      </div>
      {checked.length > 0 && (
        <div className="selection">
          <strong>{t("memory.selected", { n: checked.length })}</strong>
          <span className="grow" />
          <Button icon={<CopySimple size={15} />} onClick={() => void share(selected().map((x) => x.i.text))}>{t("memory.copyToShared")}</Button>
          <Button variant="primary" icon={<Trash size={15} />} onClick={() => void removeSelected()}>{t("common.delete")}</Button>
        </div>
      )}

      <div className="browse">
        <Categories
          value={agent}
          onChange={setAgent}
          options={[["all", t("memory.allAgents"), data.documents.filter((d) => d.exists).length], ...ruleAgents.map((a) => [a, agentNames[a], data.documents.filter((d) => d.exists && d.agent === a).length] as [string, string, number])]}
        />
        <div>
          <h2>{t("memory.instructions")}</h2>
          {rules.length === 0 && <p className="muted">{t("memory.noInstructions")}</p>}
          {rules.map(documentBlock)}
          {memories.length > 0 && <h2>{t("memory.memories")} ({memories.length})</h2>}
          {projects.map((project) => (
            <section key={project}>
              <h3 className="mono">{project}</h3>
              {memories.filter((m) => (m.project ?? "") === project).map(documentBlock)}
            </section>
          ))}
        </div>
      </div>

      {editing && (
        <Modal
          title={t("memory.edit")}
          onClose={() => setEditing(null)}
          footer={<Button variant="primary" onClick={() => void apply([edit(editing.doc, editing.item, editing.text)])}>{t("common.save")}</Button>}
        >
          <p className="muted mono">{editing.doc.path}</p>
          <textarea className="full" rows={6} value={editing.text} onChange={(e) => setEditing({ ...editing, text: e.target.value })} />
        </Modal>
      )}
      {skillsOf && (
        <Modal title={`${agentNames[skillsOf]}: ${t("pool.skills")}`} onClose={() => setSkillsOf(null)}>
          <ul className="inline-list">
            {data.agents.find((a) => a.agent === skillsOf)?.skills.map((s) => <li key={s}>{s}</li>)}
          </ul>
        </Modal>
      )}
    </>
  );
}

function Rules() {
  const { t, notify, explain } = useApp();
  const stored = useLoad<Rule[]>("rules_get");
  const [rules, setRules] = useState<Rule[]>([]);
  const [changes, setChanges] = useState<Change[] | null>(null);

  useEffect(() => {
    if (stored.data) setRules(stored.data);
  }, [stored.data]);

  const update = (next: Rule[]) => {
    setRules(next);
    void call("rules_save", { rules: next }).catch((e) => notify(explain(e), true));
  };
  const patch = (id: string, change: Partial<Rule>) => update(rules.map((r) => (r.id === id ? { ...r, ...change } : r)));

  const preview = async () => {
    try {
      const result = await call<Change[]>("rules_preview", { rules });
      if (result.length) setChanges(result);
      else notify(t("memory.noChanges"));
    } catch (e) {
      notify(explain(e), true);
    }
  };

  const apply = async () => {
    try {
      notify(t("memory.applied", { n: await call<number>("rules_apply", { rules }) }));
    } catch (e) {
      notify(explain(e), true);
    }
    setChanges(null);
  };

  return (
    <Loaded {...stored} ready={!!stored.data}>
      {rules.length === 0 && <p className="empty muted">{t("memory.noRules")}</p>}
      <ul className="rows">
        {rules.map((rule) => (
          <li className="row" key={rule.id}>
            <div className="row-main">
              <div className="rule">
                <select value={rule.kind} onChange={(e) => patch(rule.id, { kind: e.target.value as Rule["kind"] })} data-kind={rule.kind}>
                  <option value="do">{t("memory.do")}</option>
                  <option value="dont">{t("memory.dont")}</option>
                </select>
                <textarea
                  rows={2}
                  value={rule.text}
                  placeholder={t("memory.ruleText")}
                  onChange={(e) => setRules(rules.map((r) => (r.id === rule.id ? { ...r, text: e.target.value } : r)))}
                  onBlur={() => update(rules)}
                />
              </div>
              <div className="chips">
                {ruleAgents.map((id) => {
                  const on = rule.agents.includes(id);
                  return (
                    <Chip key={id} on={on} onClick={() => patch(rule.id, { agents: on ? rule.agents.filter((a) => a !== id) : [...rule.agents, id] })}>
                      {agentNames[id]}
                    </Chip>
                  );
                })}
              </div>
            </div>
            <Button variant="quiet" aria-label={t("common.delete")} onClick={() => update(rules.filter((r) => r.id !== rule.id))}>
              <Trash size={16} />
            </Button>
          </li>
        ))}
      </ul>
      <div className="toolbar">
        <Button icon={<Plus size={15} />} onClick={() => update([...rules, newRule("do", "", [...ruleAgents])])}>{t("memory.addRule")}</Button>
        <span className="grow" />
        <Button variant="primary" onClick={() => void preview()}>{t("memory.preview")}</Button>
      </div>

      {changes && (
        <Modal
          wide
          title={t("memory.preview")}
          onClose={() => setChanges(null)}
          footer={
            <>
              <Button onClick={() => setChanges(null)}>{t("common.cancel")}</Button>
              <Button variant="primary" onClick={() => void apply()}>{t("memory.apply")}</Button>
            </>
          }
        >
          {changes.map((c) => (
            <section key={c.path}>
              <h3 className="mono">{c.path}</h3>
              {c.before === null && <p className="muted">{t("memory.newFile")}</p>}
              {c.after === null && <p className="muted">{t("memory.deletedFile")}</p>}
              {c.warning === "opencode-shadows-claude" && <Warning>{t("memory.shadowWarning")}</Warning>}
              <pre className="diff">
                {diffLines(c.before ?? "", c.after ?? "").map((line, i) => (
                  <div key={i} data-kind={line.kind}>{line.kind} {line.text}</div>
                ))}
              </pre>
            </section>
          ))}
        </Modal>
      )}
    </Loaded>
  );
}

function FilesTab({ initial }: { initial: string | null }) {
  const { t, confirm, notify, explain } = useApp();
  const files = useLoad<MemoryDocument[]>("memory_list");
  const [open, setOpen] = useState<string | null>(null);
  const [content, setContent] = useState("");
  const [saved, setSaved] = useState("");
  const [checked, setChecked] = useState<string[]>([]);
  const [filter, setFilter] = useState("");
  const dirty = content !== saved;

  const select = async (path: string) => {
    if (dirty && !(await confirm({ title: t("memory.unsaved"), body: "" }))) return;
    try {
      const text = await call<string>("memory_read", { path });
      setOpen(path);
      setContent(text);
      setSaved(text);
    } catch (e) {
      notify(explain(e), true);
    }
  };

  useEffect(() => {
    if (initial) void select(initial);
  }, [initial]);

  const save = async () => {
    try {
      await call("memory_write", { path: open, content });
      setSaved(content);
      notify(t("memory.saved"));
      await files.reload();
    } catch (e) {
      notify(explain(e), true);
    }
  };

  const remove = async () => {
    if (!(await confirm({ title: t("common.delete"), body: t("memory.confirmDelete", { n: checked.length }), command: checked.join("\n"), action: t("common.delete") }))) return;
    await call("memory_delete", { paths: checked }).catch((e) => notify(explain(e), true));
    if (open && checked.includes(open)) {
      setOpen(null);
      setContent("");
      setSaved("");
    }
    setChecked([]);
    await files.reload();
  };

  const shown = files.data?.filter((f) => `${agentNames[f.agent]} ${f.label}`.toLowerCase().includes(filter.toLowerCase()));

  return (
    <Loaded {...files} ready={!!files.data}>
      <div className="editor">
        <div className="file-list">
          <SearchBox value={filter} onChange={setFilter} placeholder={t("memory.filter")} />
          {checked.length > 0 && (
            <Button icon={<Trash size={15} />} onClick={() => void remove()}>{t("memory.deleteSelected", { n: checked.length })}</Button>
          )}
          <ul>
            {shown?.map((f) => (
              <li key={`${f.agent}:${f.path}`} data-open={open === f.path}>
                <input
                  type="checkbox"
                  aria-label={f.label}
                  disabled={!f.exists}
                  checked={checked.includes(f.path)}
                  onChange={(e) => setChecked(e.target.checked ? [...checked, f.path] : checked.filter((p) => p !== f.path))}
                />
                <button type="button" onClick={() => void select(f.path)}>
                  <span className="file-name">{f.label}</span>
                  <span className="muted">
                    {agentNames[f.agent]}, {t(f.kind === "memory" ? "memory.memoryKind" : "memory.rulesKind")}
                    {!f.exists && `, ${t("memory.notCreated")}`}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </div>
        <div className="file-body">
          {open ? (
            <>
              <div className="toolbar">
                <span className="mono muted grow">{open}</span>
                <Button variant="primary" disabled={!dirty} onClick={() => void save()}>{t("common.save")}</Button>
              </div>
              <textarea value={content} onChange={(e) => setContent(e.target.value)} spellCheck={false} aria-label={open} />
            </>
          ) : (
            <p className="empty muted">{t("memory.select")}</p>
          )}
        </div>
      </div>
    </Loaded>
  );
}

function History() {
  const { t, lang, confirm, notify, explain } = useApp();
  const backups = useLoad<Backup[]>("backups_list");

  const restore = async (b: Backup) => {
    if (!(await confirm({ title: t("memory.restore"), body: t("memory.confirmRestore"), command: b.path, action: t("memory.restore") }))) return;
    await call("backup_restore", { id: b.id }).catch((e) => notify(explain(e), true));
    await backups.reload();
  };

  return (
    <Loaded {...backups} ready={!!backups.data}>
      {backups.data?.length === 0 && <p className="empty muted">{t("memory.noHistory")}</p>}
      <ul className="rows">
        {backups.data?.map((b) => (
          <Row
            key={b.id}
            title={<span className="mono">{b.path}</span>}
            meta={`${b.reason} / ${relative(b.time, lang)}`}
            actions={<Button icon={<ArrowCounterClockwise size={15} />} onClick={() => void restore(b)}>{t("memory.restore")}</Button>}
          />
        ))}
      </ul>
    </Loaded>
  );
}

export default function Memory() {
  const { t } = useApp();
  const [tab, setTab] = useState<Tab>("current");
  const [file, setFile] = useState<string | null>(null);
  const overview = useLoad<MemoryOverview>("memory_overview", undefined, [tab]);
  return (
    <Page title={t("nav.memory")} lead={t("memory.lead")}>
      <Tabs
        value={tab}
        onChange={(v) => { setTab(v); setFile(null); }}
        options={[["current", t("memory.current")], ["rules", t("memory.rules")], ["files", t("memory.files")], ["history", t("memory.history")]]}
      />
      {tab === "current" && (
        <Loaded {...overview} ready={!!overview.data}>
          {overview.data && <Current data={overview.data} reload={() => void overview.reload()} openFile={(path) => { setFile(path); setTab("files"); }} />}
        </Loaded>
      )}
      {tab === "rules" && <Rules />}
      {tab === "files" && <FilesTab initial={file} />}
      {tab === "history" && <History />}
    </Page>
  );
}
