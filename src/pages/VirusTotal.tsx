import { ArrowSquareOut, CloudArrowUp, MagnifyingGlass } from "@phosphor-icons/react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useCallback, useEffect, useState } from "react";
import { call, type VtReport } from "../api";
import { useApp, useLoad } from "../context";
import type { Key } from "../i18n";
import { locales } from "../i18n";
import { Button, Modal, Warning } from "../ui";

export function useVtError() {
  const { t, explain } = useApp();
  return (e: unknown) => {
    const key = `error.${String(e)}`;
    return key in locales.en ? t(key as Key) : explain(e);
  };
}

export function VtSummary({ report }: { report: VtReport }) {
  const { t, lang } = useApp();
  if (!report.found) return <p className="muted">{t("vt.unknown")}</p>;
  const flagged = report.malicious + report.suspicious;
  const date = (unix: number) => new Date(unix * 1000).toLocaleDateString(lang);
  return (
    <>
      <p className="figure" data-bad={flagged > 0}>{flagged} / {report.total}</p>
      <p className="muted small">{t("vt.engines")}</p>
      {report.label && <p><strong>{report.label}</strong></p>}
      <dl className="listing small">
        {report.kind && <div><dt>{t("triage.format")}</dt><dd>{report.kind}</dd></div>}
        {report.firstSeen && <div><dt>{t("vt.firstSeen")}</dt><dd>{date(report.firstSeen)}</dd></div>}
        {report.lastAnalysis && <div><dt>{t("vt.lastScan")}</dt><dd>{date(report.lastAnalysis)}</dd></div>}
        {report.names.length > 0 && <div><dt>{t("vt.names")}</dt><dd>{report.names.slice(0, 4).join(", ")}</dd></div>}
      </dl>
      {report.tags.length > 0 && <ul className="inline-list small">{report.tags.map((tag) => <li key={tag}>{tag}</li>)}</ul>}
      {report.engines.length > 0 && (
        <dl className="listing small vt-engines">
          {report.engines.map(([engine, result]) => <div key={engine}><dt>{engine}</dt><dd>{result}</dd></div>)}
        </dl>
      )}
    </>
  );
}

export default function VirusTotalCard({ sha256, path }: { sha256: string; path: string }) {
  const { t, settings, confirm, notify } = useApp();
  const hasKey = useLoad<boolean>("vt_key_has");
  const [report, setReport] = useState<VtReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const describe = useVtError();
  const page = `https://www.virustotal.com/gui/file/${sha256}`;

  const lookup = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      setReport(await call<VtReport>("vt_lookup", { kind: "file", value: sha256 }));
    } catch (e) {
      setError(describe(e));
    }
    setBusy(false);
  }, [sha256]);

  useEffect(() => {
    setReport(null);
    setError(null);
    if (settings.vtAuto && hasKey.data) void lookup();
  }, [sha256, hasKey.data]);

  const upload = async () => {
    if (!(await confirm({ title: t("vt.upload"), body: <Warning>{t("vt.uploadWarn")}</Warning>, command: path, action: t("vt.upload") }))) return;
    setBusy(true);
    try {
      await call("vt_upload", { path });
      notify(t("vt.uploaded"));
    } catch (e) {
      notify(describe(e), true);
    }
    setBusy(false);
  };

  return (
    <div className="vt">
      <h2>VirusTotal</h2>
      {report && <div className="enter"><VtSummary report={report} /></div>}
      {error && <Warning>{error}</Warning>}
      {hasKey.data === false && <p className="muted small"><a href="#settings">{t("vt.addKey")}</a></p>}
      <div className="actions">
        {hasKey.data && (
          <Button variant="primary" icon={<MagnifyingGlass size={15} />} disabled={busy} onClick={() => void lookup()}>
            {busy ? t("common.loading") : t("vt.lookup")}
          </Button>
        )}
        <Button icon={<ArrowSquareOut size={15} />} onClick={() => void openUrl(page)}>{t("vt.openPage")}</Button>
        {hasKey.data && report && !report.found && (
          <Button icon={<CloudArrowUp size={15} />} disabled={busy} onClick={() => void upload()}>{t("vt.upload")}</Button>
        )}
      </div>
    </div>
  );
}

export function IocLookup({ kind, value, onClose }: { kind: "url" | "ip" | "domain"; value: string; onClose: () => void }) {
  const { t } = useApp();
  const [report, setReport] = useState<VtReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const describe = useVtError();
  useEffect(() => {
    call<VtReport>("vt_lookup", { kind, value }).then(setReport, (e) => setError(describe(e)));
  }, [kind, value]);
  return (
    <Modal
      title="VirusTotal"
      onClose={onClose}
      footer={report ? <Button icon={<ArrowSquareOut size={15} />} onClick={() => void openUrl(report.link)}>{t("vt.openPage")}</Button> : undefined}
    >
      <p className="mono">{value}</p>
      {error ? <Warning>{error}</Warning> : report ? <VtSummary report={report} /> : <p className="muted">{t("common.loading")}</p>}
    </Modal>
  );
}
