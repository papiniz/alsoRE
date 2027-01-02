import { Copy, FloppyDisk, FolderOpen, Stop } from "@phosphor-icons/react";
import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { call, type Behaviour as Report } from "../api";
import { useApp } from "../context";
import { bytes } from "../format";
import type { Key } from "../i18n";
import { behaviourMarkdown, indicators } from "../report";
import { Button, Tabs, Warning } from "../ui";

type View = "important" | "processes" | "network" | "files" | "registry";

const over = (phase: string) => phase === "done" || phase === "failed";

function Findings({ report }: { report: Report }) {
  const { t } = useApp();
  if (!report.findings.length) {
    return <p className="empty muted">{t(over(report.phase) ? "run.clean" : "run.waiting")}</p>;
  }
  return (
    <ul className="findings">
      {report.findings.map((f) => (
        <li key={f.id} data-severity={f.severity}>
          <h3>
            {t(`finding.${f.id}` as Key)}
            <span className="tag">{t(`severity.${f.severity}` as Key)}</span>
            {f.attack.map((a) => <span className="tag mono" key={a}>{a}</span>)}
          </h3>
          <ul className="mono">{f.evidence.map((e) => <li key={e}>{e}</li>)}</ul>
        </li>
      ))}
    </ul>
  );
}

function Processes({ report }: { report: Report }) {
  const { t } = useApp();
  return (
    <>
      <ul className="tree">
        {report.processes.map((p, i) => (
          <li key={`${p.pid}-${i}`} style={{ paddingLeft: p.depth * 22 }}>
            <strong>{p.image}</strong> <span className="muted small">PID {p.pid}{p.ended ? "" : `, ${t("run.alive")}`}</span>
            <code>{p.cmd}</code>
            {p.decoded && <pre className="log">{p.decoded}</pre>}
          </li>
        ))}
      </ul>
      {report.scripts.length > 0 && (
        <>
          <h2>{t("run.scripts")}</h2>
          {report.scripts.map((s, i) => <pre className="log" key={i}>{s}</pre>)}
        </>
      )}
    </>
  );
}

function Network({ report }: { report: Report }) {
  const { t } = useApp();
  if (!report.requests.length && !report.connections.length && !report.domains.length && !report.tls.length) return <p className="empty muted">{t("run.none")}</p>;
  return (
    <>
      {report.requests.length > 0 && <h2>{t("run.sent")}</h2>}
      {report.requests.map((r, i) => (
        <details className="document" key={i} open={i < 3}>
          <summary>
            <span className="tag mono">{r.method}</span>
            <span className="grow mono address">{r.url}</span>
            <span className="muted small">{bytes(r.size)}</span>
          </summary>
          <p className="muted small">
            {r.process}
            {r.ja3 && <span className="mono"> · JA3 {r.ja3}</span>}
          </p>
          {r.headers && <pre className="log">{r.headers.trim()}</pre>}
          {r.body && <pre className="log">{r.body}</pre>}
        </details>
      ))}
      {report.tls.length > 0 && (
        <>
          <h2>{t("run.tls")}</h2>
          <table className="files">
            <tbody>
              {report.tls.map((row, i) => (
                <tr key={i}>
                  <td>
                    <span className="mono">{row.sni ?? t("run.noSni")}</span>
                    <span className="mono muted small hash">JA3 {row.ja3}</span>
                  </td>
                  <td>{!row.completed && <span className="tag bad">{t("run.tlsRejected")}</span>}</td>
                  <td className="muted">{row.process}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      {report.connections.length > 0 && (
        <>
          <h2>{t("run.connections")}</h2>
          <table className="files">
            <tbody>
              {report.connections.map((c, i) => (
                <tr key={i}>
                  <td className="mono">{c.target}:{c.port}</td>
                  <td className="muted">{c.udp ? "UDP" : "TCP"}</td>
                  <td className="muted">{c.process}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      {report.domains.length > 0 && (
        <>
          <h2>{t("run.domains")}</h2>
          <ul className="inline-list mono">{report.domains.map((d) => <li key={d}>{d}</li>)}</ul>
        </>
      )}
    </>
  );
}

function Files({ report }: { report: Report }) {
  const { t } = useApp();
  if (!report.drops.length && !report.files.length) return <p className="empty muted">{t("run.none")}</p>;
  return (
    <>
      {report.drops.length > 0 && (
        <>
          <h2>{t("run.drops")}</h2>
          <p className="muted small">{t("run.dropsNote")}</p>
          <table className="files">
            <tbody>
              {report.drops.map((d) => (
                <tr key={`${d.path}${d.sha256}`}>
                  <td>
                    <span className="mono">{d.path}</span>
                    <span className="mono muted small hash">{d.sha256}</span>
                  </td>
                  <td>{d.program && <span className="tag bad">{t("run.program")}</span>}</td>
                  <td className="muted">{bytes(d.size)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      <h2>{t("run.fileChanges")}</h2>
      <table className="files">
        <tbody>
          {report.files.map((f, i) => (
            <tr key={i}>
              <td className="muted">{t(`run.op.${f.op}` as Key)}</td>
              <td className="mono">{f.path}</td>
              <td className="muted">{f.process}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

function Registry({ report }: { report: Report }) {
  const { t } = useApp();
  if (!report.persistence.length && !report.registry.length) return <p className="empty muted">{t("run.none")}</p>;
  return (
    <>
      {report.persistence.length > 0 && (
        <>
          <h2>{t("finding.persistence")}</h2>
          <table className="files">
            <tbody>
              {report.persistence.map(([place, entry]) => (
                <tr key={`${place}${entry}`}><td className="mono">{entry}<span className="muted small hash">{place}</span></td></tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      <h2>{t("run.writes")}</h2>
      <table className="files">
        <tbody>
          {report.registry.map((r, i) => (
            <tr key={i}>
              <td className="mono">
                {r.delete ? `${t("run.op.delete")}: ` : ""}{r.key}{r.value && `\\${r.value}`}
                {r.data && <span className="muted small hash">{r.data}</span>}
              </td>
              <td className="muted">{r.process}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

export default function Behaviour({ id, name }: { id: string; name: string }) {
  const { t, notify, explain } = useApp();
  const [report, setReport] = useState<Report | null>(null);
  const [view, setView] = useState<View>("important");

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    let stopped = false;
    const poll = async () => {
      try {
        const next = await call<Report>("monitor_report", { id });
        if (stopped) return;
        setReport(next);
        if (over(next.phase)) return;
      } catch (e) {
        notify(explain(e), true);
        return;
      }
      timer = setTimeout(() => void poll(), 2000);
    };
    void poll();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [id]);

  if (!report) return <p className="empty muted">{t("run.waiting")}</p>;

  const store = async () => {
    const path = await save({ defaultPath: `${name}.behaviour.md`, filters: [{ name: "Markdown", extensions: ["md"] }, { name: "JSON", extensions: ["json"] }] });
    if (!path) return;
    const content = path.toLowerCase().endsWith(".json") ? JSON.stringify(report, null, 2) : behaviourMarkdown(name, report);
    await call("report_save", { path, content }).then(() => notify(t("triage.saved")), (e) => notify(explain(e), true));
  };

  const count: Record<View, number> = {
    important: report.findings.length,
    processes: report.processes.length,
    network: report.requests.length + report.connections.length + report.tls.length,
    files: report.files.length,
    registry: report.registry.length + report.persistence.length,
  };

  return (
    <div className="behaviour enter">
      <div className="run-bar">
        <div className="grow">
          <strong>{t(`run.phase.${report.phase}` as Key)}</strong>
          {report.total > 0 && !over(report.phase) && (
            <>
              <span className="muted small"> {report.elapsed} / {report.total} s</span>
              <progress value={report.elapsed} max={report.total} />
            </>
          )}
        </div>
        {report.phase === "running" && <Button icon={<Stop size={15} weight="fill" />} onClick={() => void call("monitor_stop", { id }).catch((e) => notify(explain(e), true))}>{t("run.finish")}</Button>}
        <Button icon={<FolderOpen size={15} />} onClick={() => void call("monitor_folder", { id }).catch((e) => notify(explain(e), true))}>{t("run.folder")}</Button>
        <Button icon={<Copy size={15} />} onClick={() => void navigator.clipboard.writeText(indicators(report)).then(() => notify(t("triage.copied")))}>{t("run.indicators")}</Button>
        <Button icon={<FloppyDisk size={15} />} onClick={() => void store()}>{t("common.save")}</Button>
      </div>
      {report.notes.map((n) => <Warning key={n}>{n}</Warning>)}
      <Tabs
        value={view}
        onChange={setView}
        options={(Object.keys(count) as View[]).map((v) => [v, `${t(`run.view.${v}` as Key)} (${count[v]})`])}
      />
      {view === "important" && <Findings report={report} />}
      {view === "processes" && <Processes report={report} />}
      {view === "network" && <Network report={report} />}
      {view === "files" && <Files report={report} />}
      {view === "registry" && <Registry report={report} />}
    </div>
  );
}
