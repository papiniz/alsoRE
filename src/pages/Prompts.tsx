import { ChatCircleDots, Copy, FileArrowUp, PencilSimple, Plus, Trash } from "@phosphor-icons/react";
import { useRef, useState } from "react";
import { call, type Prompt } from "../api";
import { useApp, useLoad } from "../context";
import { fillPrompt, readPrompts } from "../format";
import { reportMarkdown } from "../report";
import { Button, Loaded, Modal, Page, SearchBox } from "../ui";

export default function Prompts() {
  const { t, report, confirm, notify, explain } = useApp();
  const stored = useLoad<Prompt[]>("prompts_get");
  const [query, setQuery] = useState("");
  const [editing, setEditing] = useState<Prompt | null>(null);
  const picker = useRef<HTMLInputElement>(null);

  const save = async (next: Prompt[]) => {
    try {
      await call("prompts_save", { prompts: next });
      await stored.reload();
    } catch (e) {
      notify(explain(e), true);
    }
  };

  const filled = (p: Prompt) =>
    fillPrompt(p.text, report ? { file: report.path, hash: report.sha256, report: reportMarkdown(report, 60) } : null);

  const keep = async () => {
    if (!editing?.text.trim()) return;
    const title = editing.title.trim() || editing.text.trim().split("\n")[0].slice(0, 60);
    const next = { ...editing, title };
    const all = stored.data ?? [];
    await save(all.some((p) => p.id === next.id) ? all.map((p) => (p.id === next.id ? next : p)) : [next, ...all]);
    setEditing(null);
  };

  const load = async (files: File[]) => {
    const added: Prompt[] = [];
    for (const file of files) {
      try {
        if (file.size > 500_000) throw new Error("too large");
        added.push(...readPrompts(file.name, await file.text()).map((p) => ({ id: crypto.randomUUID(), ...p })));
      } catch {
        notify(t("prompts.unreadable", { name: file.name }), true);
      }
    }
    const all = stored.data ?? [];
    const fresh = added.filter((p) => !all.some((x) => x.text === p.text));
    if (!fresh.length) return;
    await save([...fresh, ...all]);
    notify(t("prompts.imported", { count: fresh.length }));
  };

  const remove = async (p: Prompt) => {
    if (await confirm({ title: t("common.delete"), body: p.title, action: t("common.delete") })) {
      await save((stored.data ?? []).filter((x) => x.id !== p.id));
    }
  };

  const toChat = (p: Prompt) => {
    sessionStorage.setItem("chat-draft", filled(p));
    location.hash = "#chat";
  };

  const q = query.trim().toLowerCase();
  const shown = stored.data?.filter((p) => !q || `${p.title} ${p.text}`.toLowerCase().includes(q)) ?? [];

  return (
    <Page
      title={t("nav.prompts")}
      lead={t("prompts.lead")}
      actions={
        <>
          <SearchBox value={query} onChange={setQuery} placeholder={t("common.search")} />
          <input
            ref={picker}
            type="file"
            accept=".md,.txt,.json"
            multiple
            hidden
            onChange={(e) => {
              void load([...(e.target.files ?? [])]);
              e.target.value = "";
            }}
          />
          <Button icon={<FileArrowUp size={15} />} disabled={!stored.data} onClick={() => picker.current?.click()}>{t("prompts.import")}</Button>
          <Button variant="primary" icon={<Plus size={15} />} onClick={() => setEditing({ id: crypto.randomUUID(), title: "", text: "" })}>{t("prompts.add")}</Button>
        </>
      }
    >
      <Loaded {...stored} ready={!!stored.data}>
        <p className="muted note">{t("prompts.fields")}</p>
        {stored.data?.length === 0 && <p className="empty muted">{t("prompts.empty")}</p>}
        <div className="grid">
          {shown.map((p, i) => (
            <article className="card" key={p.id} style={{ "--i": Math.min(i, 24) } as React.CSSProperties}>
              <h3>{p.title}</h3>
              <p>{p.text}</p>
              <footer>
                <Button variant="primary" icon={<Copy size={15} />} onClick={() => void navigator.clipboard.writeText(filled(p)).then(() => notify(t("triage.copied")))}>{t("menu.copy")}</Button>
                <span className="grow" />
                <Button variant="quiet" title={t("triage.ask")} aria-label={t("triage.ask")} onClick={() => toChat(p)}><ChatCircleDots size={17} /></Button>
                <Button variant="quiet" title={t("memory.edit")} aria-label={t("memory.edit")} onClick={() => setEditing(p)}><PencilSimple size={16} /></Button>
                <Button variant="quiet" title={t("common.delete")} aria-label={t("common.delete")} onClick={() => void remove(p)}><Trash size={16} /></Button>
              </footer>
            </article>
          ))}
        </div>
      </Loaded>
      {editing && (
        <Modal wide title={t("prompts.add")} onClose={() => setEditing(null)} footer={<Button variant="primary" onClick={() => void keep()}>{t("common.save")}</Button>}>
          <label className="field">
            {t("pool.name")}
            <input value={editing.title} onChange={(e) => setEditing({ ...editing, title: e.target.value })} />
          </label>
          <label className="field">
            {t("prompts.text")}
            <textarea rows={10} value={editing.text} onChange={(e) => setEditing({ ...editing, text: e.target.value })} />
          </label>
        </Modal>
      )}
    </Page>
  );
}
