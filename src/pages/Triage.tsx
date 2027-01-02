import { AppWindow, Bug, ChatCircleDots, Copy, FileArrowUp, FileText, FloppyDisk, MagnifyingGlass, Scroll, ShieldCheck } from "@phosphor-icons/react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { call, type TriageReport, type Workbench } from "../api";
import { useApp, useLoad } from "../context";
import { bytes } from "../format";
import type { Key } from "../i18n";
import { Button, Modal, Page, SearchBox, Tabs, Warning } from "../ui";
import { reportMarkdown } from "../report";
import Menu from "../Menu";
import VirusTotalCard, { IocLookup } from "./VirusTotal";
import Behaviour from "./Behaviour";

type Tab = "summary" | "sections" | "imports" | "strings" | "run";
const SANDBOX_COMMAND = "Enable-WindowsOptionalFeature -Online -FeatureName Containers-DisposableClientVM -All";

function Hash({ label, value }: { label: string; value: string }) {
  const { t, notify } = useApp();
  return (
    <div>
      <dt>{label}</dt>
      <dd className="mono">
        {value}
        <button type="button" className="icon-button" aria-label={`${t("menu.copy")} ${label}`} onClick={() => void navigator.clipboard.writeText(value).then(() => notify(t("triage.copied")))}>
          <Copy size={14} />
        </button>
      </dd>
    </div>
  );
}

function Summary({ r }: { r: TriageReport }) {
  const { t, lang } = useApp();
  const capabilities = Object.entries(r.capabilities);
  return (
    <div className="split enter">
      <div>
        <dl className="listing">
          <div><dt>{t("triage.format")}</dt><dd>{[r.format, r.arch, r.dotnet && ".NET"].filter(Boolean).join(", ")}</dd></div>
          <div><dt>{t("triage.size")}</dt><dd>{bytes(r.size)}</dd></div>
          {r.entry !== null && <div><dt>Entry</dt><dd className="mono">0x{r.entry.toString(16)}</dd></div>}
          {r.timestamp && <div><dt>{t("triage.linked")}</dt><dd>{new Date(r.timestamp * 1000).toLocaleString(lang)}</dd></div>}
          <div><dt>{t("triage.entropy")}</dt><dd>{r.entropy.toFixed(2)}</dd></div>
          <Hash label="MD5" value={r.md5} />
          <Hash label="SHA-1" value={r.sha1} />
          <Hash label="SHA-256" value={r.sha256} />
        </dl>
      </div>
      <div>
        <VirusTotalCard sha256={r.sha256} path={r.path} />
        <h2>{t("triage.packer")}</h2>
        {r.packer.names.length ? <Warning>{r.packer.names.join(", ")}</Warning> : <p>{t("triage.noPacker")}</p>}
        <p className="muted small">{t(r.packer.source === "die" ? "triage.byDie" : "triage.byHeuristic")}</p>
        {r.protections.length > 0 && (
          <>
            <h2>{t("triage.protections")}</h2>
            <ul className="inline-list">
              {r.protections.map(([name, on]) => <li key={name} className={on ? "on" : "off"}>{name}</li>)}
            </ul>
          </>
        )}
        {capabilities.length > 0 && (
          <>
            <h2>{t("triage.behaviour")}</h2>
            <dl className="listing">
              {capabilities.map(([code, names]) => (
                <div key={code}>
                  <dt>{t(`triage.cap.${code}` as Key)}</dt>
                  <dd className="mono small">{names.slice(0, 4).join(", ")}{names.length > 4 ? ` +${names.length - 4}` : ""}</dd>
                </div>
              ))}
            </dl>
          </>
        )}
      </div>
    </div>
  );
}

function Sections({ r }: { r: TriageReport }) {
  return (
    <table className="files enter">
      <thead>
        <tr><th>Name</th><th>Flags</th><th>Virtual</th><th>Raw</th><th>Entropy</th></tr>
      </thead>
      <tbody>
        {r.sections.map((s, i) => (
          <tr key={`${s.name}${i}`}>
            <td className="mono">{s.name}</td>
            <td className="mono">{s.flags}</td>
            <td>{bytes(s.virtualSize)}</td>
            <td>{bytes(s.rawSize)}</td>
            <td>
              <span className="entropy" data-high={s.entropy > 7.2}><i style={{ width: `${(s.entropy / 8) * 100}%` }} /></span>
              {s.entropy.toFixed(2)}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Imports({ r }: { r: TriageReport }) {
  const { t } = useApp();
  const [query, setQuery] = useState("");
  const q = query.toLowerCase();
  const libraries = r.imports
    .map((l) => ({ ...l, functions: l.functions.filter((f) => !q || f.toLowerCase().includes(q) || l.name.toLowerCase().includes(q)) }))
    .filter((l) => l.functions.length);
  return (
    <div className="enter">
      <div className="toolbar"><SearchBox className="grow" value={query} onChange={setQuery} placeholder={t("triage.filter")} /></div>
      {libraries.map((l) => (
        <details className="document" key={l.name} open={!!q}>
          <summary><strong className="grow">{l.name}</strong><span className="muted">{l.functions.length}</span></summary>
          <ul className="inline-list mono">{l.functions.slice(0, 500).map((f) => <li key={f}>{f}</li>)}</ul>
        </details>
      ))}
      {r.exports.length > 0 && (
        <details className="document">
          <summary><strong className="grow">Exports</strong><span className="muted">{r.exports.length}</span></summary>
          <ul className="inline-list mono">{r.exports.slice(0, 500).map((f) => <li key={f}>{f}</li>)}</ul>
        </details>
      )}
    </div>
  );
}

function Strings({ r }: { r: TriageReport }) {
  const { t } = useApp();
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState("all");
  const [limit, setLimit] = useState(200);
  const [ioc, setIoc] = useState<{ kind: "url" | "ip"; value: string } | null>(null);
  const address = (s: { kind: string; value: string }) =>
    s.kind === "url" ? /https?:\/\/[^\s"'<>]+/.exec(s.value)?.[0] : s.kind === "ip" ? /\d{1,3}(\.\d{1,3}){3}/.exec(s.value)?.[0] : undefined;
  const kinds = [...new Set(r.strings.map((s) => s.kind))];
  const q = query.toLowerCase();
  const found = r.strings.filter((s) => (kind === "all" || s.kind === kind) && (!q || s.value.toLowerCase().includes(q)));
  return (
    <div className="enter">
      <div className="toolbar">
        <Tabs value={kind} onChange={(k) => { setKind(k); setLimit(200); }} options={[["all", t("cat.all")], ...kinds.map((k) => [k, k] as [string, string])]} />
        <SearchBox className="grow" value={query} onChange={setQuery} placeholder={t("triage.filter")} />
      </div>
      <p className="muted small">{t("triage.shown", { shown: Math.min(limit, found.length), total: r.stringCount })}</p>
      <table className="files strings">
        <tbody>
          {found.slice(0, limit).map((s) => (
            <tr key={`${s.offset}${s.wide}`}>
              <td className="mono muted">{s.offset.toString(16).padStart(8, "0")}</td>
              <td className="mono value">{s.value}</td>
              <td className="muted small">
                {s.kind !== "plain" && s.kind}
                {address(s) && (
                  <button type="button" className="icon-button" title="VirusTotal" aria-label={`VirusTotal: ${address(s)}`} onClick={() => setIoc({ kind: s.kind as "url" | "ip", value: address(s)! })}>
                    <MagnifyingGlass size={14} />
                  </button>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {found.length > limit && <div className="more"><Button onClick={() => setLimit(limit + 400)}>{t("store.showMore")}</Button></div>}
      {ioc && <IocLookup kind={ioc.kind} value={ioc.value} onClose={() => setIoc(null)} />}
    </div>
  );
}

export default function Triage() {
  const { t, confirm, notify, explain, dropped, setDropped, report, setReport, setChat, finished, run, setRun } = useApp();
  const bench = useLoad<Workbench>("workbench_info", undefined, [finished]);
  const [loading, setLoading] = useState(false);
  const [tab, setTab] = useState<Tab>("summary");
  const [sandbox, setSandbox] = useState(false);
  const [off, setOff] = useState<string[]>([]);
  const [mode, setMode] = useState<"watch" | "open">("watch");
  const [seconds, setSeconds] = useState(120);
  const [fake, setFake] = useState(true);
  const [hide, setHide] = useState(true);
  const [profile, setProfile] = useState("all");
  const [kernel, setKernel] = useState(false);
  const driver = useLoad<{ ready: boolean; folder: string }>("kernel_state");
  const watched = report && run?.sha256 === report.sha256 ? run : null;

  const analyze = async (path: string) => {
    setLoading(true);
    try {
      setReport(await call<TriageReport>("triage_analyze", { path }));
      setTab("summary");
    } catch (e) {
      notify(explain(e), true);
    }
    setLoading(false);
  };

  useEffect(() => {
    if (!dropped) return;
    setDropped(null);
    void analyze(dropped);
  }, [dropped]);

  const choose = async () => {
    const path = await open({ multiple: false });
    if (typeof path === "string") await analyze(path);
  };

  const openIn = async (tool: Workbench["tools"][number]) => {
    if (!report) return;
    if (tool.runs && !(await confirm({ title: t("triage.openIn", { tool: tool.name }), body: <Warning>{t("triage.debugWarn")}</Warning>, command: report.path }))) return;
    await call("workbench_open", { tool: tool.id, path: report.path }).catch((e) => notify(explain(e), true));
  };

  const startSandbox = async () => {
    if (!report) return;
    setSandbox(false);
    try {
      if (mode === "open") {
        const tools = bench.data?.sandbox.tools.map(([id]) => id).filter((id) => !off.includes(id)) ?? [];
        await call("sandbox_start", { path: report.path, tools });
        return;
      }
      if (!fake && !(await confirm({ title: t("run.real"), body: <Warning>{t("run.realWarn")}</Warning>, command: report.path }))) return;
      const id = await call<string>("monitor_start", { path: report.path, options: { seconds, fakeNetwork: fake, hideVm: hide, kernel: kernel && driver.data?.ready === true, profile } });
      setRun({ id, sha256: report.sha256 });
      setTab("run");
    } catch (e) {
      notify(explain(e), true);
    }
  };

  const saveReport = async () => {
    if (!report) return;
    const path = await save({ defaultPath: `${report.name}.triage.md`, filters: [{ name: "Markdown", extensions: ["md"] }, { name: "JSON", extensions: ["json"] }] });
    if (!path) return;
    const content = path.toLowerCase().endsWith(".json") ? JSON.stringify(report, null, 2) : reportMarkdown(report);
    await call("report_save", { path, content }).then(() => notify(t("triage.saved")), (e) => notify(explain(e), true));
  };

  const ask = () => {
    if (!report) return;
    setChat((c) => ({ ...c, attachment: { name: report.name, text: reportMarkdown(report, 60) } }));
    location.hash = "#chat";
  };

  const drop = (
    <button type="button" className="drop" onClick={() => void choose()}>
      <FileArrowUp size={44} weight="duotone" aria-hidden />
      <strong>{loading ? t("triage.analyzing") : t("triage.drop")}</strong>
      <span className="muted">{t("triage.dropNote")}</span>
    </button>
  );

  return (
    <Page title={t("nav.triage")} lead={t("triage.lead")} actions={report ? <Button icon={<FileArrowUp size={15} />} disabled={loading} onClick={() => void choose()}>{t("triage.other")}</Button> : undefined}>
      {!report || loading ? (
        <div data-busy={loading}>{drop}</div>
      ) : (
        <>
          <h2 className="file-title">{report.name}</h2>
          <p className="mono muted">{report.path}</p>
          <div className="triage-bar">
            <Button variant="primary" className="large" icon={<ShieldCheck size={18} weight="fill" />} onClick={() => setSandbox(true)}>{t("triage.sandbox")}</Button>
            <Menu
              label={t("triage.openWith")}
              icon={<AppWindow size={18} />}
              items={(bench.data?.tools ?? []).map((tool) => ({ label: tool.name, icon: tool.runs ? <Bug size={16} /> : <AppWindow size={16} />, run: () => void openIn(tool) }))}
            />
            <Menu
              label={t("triage.report")}
              icon={<FileText size={18} />}
              items={[
                { label: t("triage.save"), icon: <FloppyDisk size={16} />, run: () => void saveReport() },
                { label: t("triage.copyCommand"), icon: <Copy size={16} />, run: () => void navigator.clipboard.writeText(`/triage "${report.path}"`).then(() => notify(t("triage.copied"))) },
                { label: t("triage.ask"), icon: <ChatCircleDots size={16} />, run: ask },
                { label: t("triage.prompts"), icon: <Scroll size={16} />, run: () => { location.hash = "#prompts"; } },
              ]}
            />
          </div>
          <Tabs
            value={tab === "run" && !watched ? "summary" : tab}
            onChange={setTab}
            options={[
              ...(watched ? [["run", t("run.title")] as [Tab, string]] : []),
              ["summary", t("triage.summary")],
              ["sections", `${t("triage.sections")} (${report.sections.length})`],
              ["imports", `${t("triage.imports")} (${report.imports.reduce((n, l) => n + l.functions.length, 0)})`],
              ["strings", `${t("triage.strings")} (${report.stringCount})`],
            ]}
          />
          {tab === "run" && watched && <Behaviour id={watched.id} name={report.name} />}
          {(tab === "summary" || (tab === "run" && !watched)) && <Summary r={report} />}
          {tab === "sections" && <Sections r={report} />}
          {tab === "imports" && <Imports r={report} />}
          {tab === "strings" && <Strings r={report} />}
        </>
      )}

      {sandbox && report && (
        <Modal
          title={t("triage.sandbox")}
          onClose={() => setSandbox(false)}
          footer={bench.data?.sandbox.available ? <Button variant="primary" onClick={() => void startSandbox()}>{t(mode === "watch" ? "run.start" : "run.open")}</Button> : undefined}
        >
          {bench.data?.sandbox.available ? (
            <>
              <Tabs value={mode} onChange={setMode} options={[["watch", t("run.watch")], ["open", t("run.open")]]} />
              {mode === "watch" ? (
                <>
                  <p>{t("run.note")}</p>
                  <h3 className="kit-group">{t("run.duration")}</h3>
                  <Tabs value={String(seconds)} onChange={(v) => setSeconds(Number(v))} options={[60, 120, 300, 600].map((n) => [String(n), `${n / 60} ${t("run.minutes")}`] as [string, string])} />
                  <h3 className="kit-group">{t("run.network")}</h3>
                  <Tabs value={fake ? "fake" : "real"} onChange={(v) => setFake(v === "fake")} options={[["fake", t("run.fake")], ["real", t("run.real")]]} />
                  <p className={fake ? "muted small" : "bad small"}>{t(fake ? "run.fakeNote" : "run.realWarn")}</p>
                  <label className="check">
                    <input type="checkbox" checked={hide} onChange={(e) => setHide(e.target.checked)} />
                    {t("run.hideVm")}
                  </label>
                  <p className="muted small">{t("run.hideVmNote")}</p>
                  <label className="check">
                    <input type="checkbox" checked={kernel} disabled={driver.data?.ready !== true} onChange={(e) => setKernel(e.target.checked)} />
                    {t("run.kernel")}
                  </label>
                  <p className="muted small">{driver.data?.ready ? t("run.kernelNote") : t("run.kernelMissing", { folder: driver.data?.folder ?? "" })}</p>
                  <h3 className="kit-group">{t("run.profile")}</h3>
                  <Tabs
                    value={profile}
                    onChange={setProfile}
                    options={(["none", "office", "developer", "crypto", "gamer", "all"] as const).map((p) => [p, t(`run.profile.${p}` as Key)] as [string, string])}
                  />
                  <p className="muted small">{t(fake ? "run.profileNote" : "run.profileReal")}</p>
                </>
              ) : (
                <>
                  <p>{t("triage.sandboxNote")}</p>
                  <h3 className="kit-group">{t("triage.sandboxTools")}</h3>
                  {bench.data.sandbox.tools.map(([id, name]) => (
                    <label className="check" key={id}>
                      <input type="checkbox" checked={!off.includes(id)} onChange={(e) => setOff(e.target.checked ? off.filter((x) => x !== id) : [...off, id])} />
                      {name}
                    </label>
                  ))}
                </>
              )}
            </>
          ) : (
            <>
              <Warning>{t("triage.sandboxOff")}</Warning>
              <pre className="command">{SANDBOX_COMMAND}</pre>
            </>
          )}
        </Modal>
      )}
    </Page>
  );
}
