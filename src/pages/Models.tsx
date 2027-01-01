import { CaretDown, CaretRight, DownloadSimple, Heart, Lock, Trash } from "@phosphor-icons/react";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { call, type Files, type LocalModels, type Model, type Variant } from "../api";
import { useApp, useLoad } from "../context";
import { bytes, compact, fit } from "../format";
import { Button, Loaded, Logo, Modal, Page, Row, SearchBox, Skeleton, Tabs, Warning } from "../ui";

function ModelFiles({ repo }: { repo: string }) {
  const { t, confirm, notify, explain } = useApp();
  const files = useLoad<Files>("hf_files", { repo });

  const download = async (v: Variant) => {
    const yes = await confirm({
      title: t("models.confirmDownload", { size: bytes(v.size) }),
      body: t("models.confirmDownloadBody", { repo, file: v.name }),
      action: t("models.download"),
    });
    if (yes) await call("model_download", { repo, variant: v.name }).catch((e) => notify(explain(e), true));
  };

  return (
    <Loaded {...files} ready={!!files.data} error={files.error === "gated" ? t("models.gated") : files.error}>
      {files.data?.variants.length === 0 && <p className="muted">{t("models.noFiles")}</p>}
      <table className="files">
        <tbody>
          {files.data?.variants.map((v) => {
            const f = fit(v.size, files.data!.vram, files.data!.ram);
            return (
              <tr key={v.name}>
                <td className="mono">{v.quant || v.name}</td>
                <td>{bytes(v.size)}</td>
                <td className={f === "none" ? "bad" : "muted"}>
                  {t(f === "gpu" ? "models.fitsGpu" : f === "ram" ? "models.fitsRam" : "models.tooBig")}
                </td>
                <td>
                  <Button icon={<DownloadSimple size={15} />} onClick={() => void download(v)}>{t("models.download")}</Button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </Loaded>
  );
}

type Sort = "likes" | "downloads" | "trendingScore" | "lastModified";
const SORTS: Sort[] = ["likes", "downloads", "trendingScore", "lastModified"];
const STEP = 40;

function Find() {
  const { t, lang, explain } = useApp();
  const [kind, setKind] = useState<"regular" | "abliterated">("regular");
  const [sort, setSort] = useState<Sort>("likes");
  const [query, setQuery] = useState("");
  const [limit, setLimit] = useState(STEP);
  const [results, setResults] = useState<Model[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const latest = useRef(0);

  const search = async () => {
    const ticket = ++latest.current;
    setLoading(true);
    setError(null);
    try {
      const found = await call<Model[]>("hf_search", { query, kind, sort, limit });
      if (ticket === latest.current) setResults(found);
    } catch (e) {
      if (ticket === latest.current) setError(explain(e));
    } finally {
      if (ticket === latest.current) setLoading(false);
    }
  };

  useEffect(() => {
    void search();
  }, [kind, sort, limit]);

  return (
    <>
      <form className="toolbar" onSubmit={(e: FormEvent) => { e.preventDefault(); setOpen(null); void search(); }}>
        <Tabs
          value={kind}
          onChange={(k) => { setKind(k); setLimit(STEP); setOpen(null); }}
          options={[["regular", t("models.regular")], ["abliterated", t("models.abliterated")]]}
        />
        <SearchBox className="grow" value={query} onChange={setQuery} placeholder={t("models.placeholder")} />
        <button type="submit" className="button primary" disabled={loading}>{t("common.search")}</button>
        <label className="select">
          {t("models.sort")}
          <select value={sort} onChange={(e) => setSort(e.target.value as Sort)}>
            {SORTS.map((s) => <option key={s} value={s}>{t(`models.sort.${s}`)}</option>)}
          </select>
        </label>
      </form>
      {kind === "abliterated" && <Warning>{t("models.abliteratedNote")}</Warning>}
      {error && <Warning>{error}</Warning>}
      {loading && !results?.length && <Skeleton />}
      {!loading && results?.length === 0 && <p className="empty muted">{t("models.noResults")}</p>}
      <div className={`model-list ${loading ? "stale" : ""}`}>
        {results?.map((m, i) => {
          const [owner, name] = m.id.split("/");
          return (
            <article className="model" key={m.id} data-open={open === m.id} style={{ "--i": Math.min(i, 20) } as React.CSSProperties}>
              <button type="button" className="model-head" aria-expanded={open === m.id} onClick={() => setOpen(open === m.id ? null : m.id)}>
                <Logo name={owner} size={36} />
                <span className="model-name">
                  <strong>{name}</strong>
                  <span className="muted">{owner}</span>
                </span>
                {m.gated && <Lock size={16} aria-label={t("models.gated")} />}
                <span className="stat" title={t("models.likes", { n: m.likes })}><Heart size={15} weight="fill" /> {compact(m.likes, lang)}</span>
                <span className="stat muted" title={t("models.downloads", { n: compact(m.downloads, lang) })}><DownloadSimple size={15} /> {compact(m.downloads, lang)}</span>
                {open === m.id ? <CaretDown size={16} /> : <CaretRight size={16} />}
              </button>
              {open === m.id && (
                <div className="model-files enter">
                  {m.gated && <Warning>{t("models.gated")}</Warning>}
                  <ModelFiles repo={m.id} />
                </div>
              )}
            </article>
          );
        })}
      </div>
      {results && results.length >= limit * 0.6 && limit < 200 && (
        <div className="more"><Button disabled={loading} onClick={() => setLimit(limit + STEP)}>{t("store.showMore")}</Button></div>
      )}
    </>
  );
}

function Local() {
  const { t, confirm, notify, explain, finished } = useApp();
  const local = useLoad<LocalModels>("models_local", undefined, [finished]);
  const [importing, setImporting] = useState<{ path: string; name: string } | null>(null);

  const remove = async (path: string, name: string) => {
    if (!(await confirm({ title: t("common.delete"), body: t("models.confirmDelete", { name }), action: t("common.delete") }))) return;
    await call("model_delete", { path }).catch((e) => notify(explain(e), true));
    await local.reload();
  };

  const runImport = async () => {
    if (!importing) return;
    try {
      await call("ollama_import", importing);
      setImporting(null);
    } catch (e) {
      notify(explain(e), true);
    }
  };

  const ollama = local.data?.ollama;
  return (
    <Loaded {...local} ready={!!local.data}>
      {local.data?.files.length === 0 && <p className="empty muted">{t("models.noLocal")}</p>}
      <ul className="rows">
        {local.data?.files.map((f) => (
          <Row
            key={f.path}
            title={f.name}
            meta={`${f.repo} / ${bytes(f.size)}`}
            actions={
              <>
                {ollama?.installed && !/-0000[2-9]-of-|-000[1-9]\d-of-/.test(f.name) && (
                  <Button onClick={() => setImporting({ path: f.path, name: f.name.replace(/(-\d{5}-of-\d{5})?\.gguf$/i, "").toLowerCase().replace(/[^a-z0-9.:_-]/g, "-") })}>
                    {t("models.import")}
                  </Button>
                )}
                <Button variant="quiet" aria-label={`${t("common.delete")}: ${f.name}`} onClick={() => void remove(f.path, f.name)}>
                  <Trash size={16} />
                </Button>
              </>
            }
          />
        ))}
      </ul>

      <h2>{t("models.ollamaModels")}</h2>
      {!ollama?.installed && <p className="muted">{t("models.ollamaMissing")}</p>}
      {ollama?.installed && !ollama.running && <p className="muted">{t("models.ollamaOff")}</p>}
      <ul className="rows">
        {ollama?.models.map((m) => <Row key={m.name} title={m.name} meta={bytes(m.size)} />)}
      </ul>

      {importing && (
        <Modal
          title={t("models.import")}
          onClose={() => setImporting(null)}
          footer={<Button variant="primary" onClick={() => void runImport()}>{t("models.import")}</Button>}
        >
          <label className="field">
            {t("models.importName")}
            <input value={importing.name} onChange={(e) => setImporting({ ...importing, name: e.target.value })} />
          </label>
        </Modal>
      )}
    </Loaded>
  );
}

export default function Models() {
  const { t } = useApp();
  const [tab, setTab] = useState<"find" | "local">("find");
  return (
    <Page title={t("nav.models")} lead={t("models.lead")}>
      <Tabs value={tab} onChange={setTab} options={[["find", t("models.find")], ["local", t("models.local")]]} />
      <div hidden={tab !== "find"}><Find /></div>
      {tab === "local" && <Local />}
    </Page>
  );
}
