import { ArrowsClockwise } from "@phosphor-icons/react";
import { agentNames, type AgentQuota, type Tokens } from "../api";
import { useApp, useLoad } from "../context";
import { compact, relative } from "../format";
import { locales, type Key } from "../i18n";
import { Button, Loaded, Logo, Meter, Page, Warning } from "../ui";

const accounts: Record<string, string> = { "claude-code": "anthropics", codex: "openai", opencode: "anomalyco", antigravity: "google-antigravity" };

export default function Quota() {
  const { t, lang, settings, save, confirm } = useApp();
  const quota = useLoad<AgentQuota[]>("quota_get", undefined, [settings.liveQuota.join()]);

  const setLive = async (q: AgentQuota, on: boolean) => {
    if (on) {
      const yes = await confirm({
        title: t("quota.liveConfirm", { agent: agentNames[q.agent] }),
        body: q.agent === "antigravity" ? t("quota.liveConfirmLocal") : t("quota.liveConfirmBody", { agent: agentNames[q.agent] }),
      });
      if (!yes) return;
    }
    const others = settings.liveQuota.filter((a) => a !== q.agent);
    await save({ liveQuota: on ? [...others, q.agent] : others });
  };

  const note = (code: string) => {
    const key = `quota.note.${code}`;
    return t((key in locales.en ? key : "quota.note.other") as Key);
  };

  const tokens = (label: string, value: Tokens) => (
    <div>
      <dt>{label}</dt>
      <dd>
        {t("quota.tokens", {
          input: compact(value.input + value.cacheWrite, lang),
          output: compact(value.output, lang),
          cache: compact(value.cacheRead, lang),
        })}
      </dd>
    </div>
  );

  return (
    <Page
      title={t("nav.quota")}
      lead={t("quota.lead")}
      actions={<Button icon={<ArrowsClockwise size={15} />} disabled={quota.loading} onClick={() => void quota.reload()}>{t("common.refresh")}</Button>}
    >
      <Loaded {...quota} ready={!!quota.data}>
        <ul className="rows">
          {quota.data?.map((q) => (
            <li className="row" key={q.agent}>
              <div className="row-main">
                <div className="row-title">
                  <Logo name={agentNames[q.agent]} account={accounts[q.agent]} size={30} />
                  {agentNames[q.agent]}
                  <span className="muted">
                    {t(q.source === "live" ? "quota.liveSource" : q.source === "local" ? "quota.local" : "quota.none")}
                    {q.observedAt ? `, ${t("quota.age", { time: relative(q.observedAt, lang) })}` : ""}
                  </span>
                </div>
                {!q.detected && <p className="muted">{t("quota.notInstalled")}</p>}
                {q.note && <Warning>{note(q.note)}</Warning>}
                {q.windows.map((w) => (
                  <div className="window" key={w.label}>
                    <span>{w.label}</span>
                    <Meter percent={w.usedPercent} label={`${agentNames[q.agent]} ${w.label}`} />
                    <strong>{t("quota.used", { n: Math.round(w.usedPercent) })}</strong>
                    <span className="muted">{w.resetsAt ? t("quota.resets", { time: relative(w.resetsAt, lang) }) : ""}</span>
                  </div>
                ))}
                {(q.tokens5h || q.tokens7d) && (
                  <dl className="listing">
                    {q.tokens5h && tokens(t("quota.window5h"), q.tokens5h)}
                    {q.tokens7d && tokens(t("quota.window7d"), q.tokens7d)}
                  </dl>
                )}
                {q.liveSupported && q.detected && (
                  <label className="check">
                    <input type="checkbox" checked={settings.liveQuota.includes(q.agent)} onChange={(e) => void setLive(q, e.target.checked)} />
                    {t("quota.live")}
                  </label>
                )}
              </div>
            </li>
          ))}
        </ul>
      </Loaded>
    </Page>
  );
}
