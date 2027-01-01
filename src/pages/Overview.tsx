import { agentNames, type AgentInfo, type AgentQuota, type GatewayStats, type Pool, type Store, type ToolPlugins } from "../api";
import { useApp, useLoad } from "../context";
import { relative } from "../format";
import { Loaded, Meter, Page } from "../ui";

export default function Overview() {
  const { t, lang, finished } = useApp();
  const agents = useLoad<AgentInfo[]>("agents_list", undefined, [finished]);
  const store = useLoad<Store>("store_list", undefined, [finished]);
  const stats = useLoad<GatewayStats>("gateway_stats");
  const quota = useLoad<AgentQuota[]>("quota_get");
  const pool = useLoad<Pool>("pool_list", undefined, [finished]);
  const tools = useLoad<ToolPlugins>("tool_plugins", undefined, [finished]);
  const library = [
    ["#store", store.data?.apps.length, "overview.apps"],
    ["#pool", pool.data?.skills.length, "overview.skills"],
    ["#pool", pool.data?.mcp.length, "overview.servers"],
    ["#store", tools.data?.plugins.length, "overview.toolPlugins"],
  ] as const;

  const s = stats.data;
  const saved = s ? Math.max(0, Math.round((s.charsIn - s.charsOut) / 4)) : 0;
  const installedTools = store.data?.apps.filter((a) => ["disasm", "debuggers", "pe", "hex"].includes(a.category) && a.installed) ?? [];
  const windows = quota.data?.flatMap((q) => q.windows.map((w) => ({ ...w, agent: q.agent }))) ?? [];

  return (
    <Page title={t("nav.overview")} lead={t("overview.lead")}>
      <h2>{t("overview.library")}</h2>
      <div className="stats">
        {library.map(([href, n, key], i) => (
          <a className="card stat-card" href={href} key={key} style={{ "--i": i } as React.CSSProperties}>
            <span className="figure">{n?.toLocaleString(lang) ?? "..."}</span>
            <span className="muted">{t(key)}</span>
          </a>
        ))}
      </div>
      <div className="split">
        <div>
          <h2>{t("overview.agents")}</h2>
          <Loaded {...agents} ready={!!agents.data}>
            <dl className="listing">
              {agents.data?.map((a) => (
                <div key={a.id}>
                  <dt>{agentNames[a.id]}</dt>
                  <dd className={a.installed ? "" : "muted"}>{a.installed ? t("overview.detected") : t("overview.notFound")}</dd>
                </div>
              ))}
            </dl>
          </Loaded>

          <h2>{t("overview.tools")}</h2>
          <Loaded {...store} ready={!!store.data}>
            {installedTools.length ? (
              <ul className="inline-list">
                {installedTools.map((a) => <li key={a.id}>{a.name}</li>)}
              </ul>
            ) : (
              <p className="muted"><a href="#store">{t("overview.noTools")}</a></p>
            )}
          </Loaded>
        </div>

        <div>
          <h2>{t("overview.savings")}</h2>
          {s && s.calls > 0 ? (
            <>
              <p className="figure">{saved.toLocaleString(lang)}</p>
              <p className="muted">{t("overview.savedTokens")}</p>
              <p className="muted">{t("overview.calls", { n: s.calls })}</p>
            </>
          ) : (
            <p className="muted">{t("overview.noSavings")}</p>
          )}

          <h2>{t("overview.quota")}</h2>
          <Loaded {...quota} ready={!!quota.data}>
            {windows.length ? (
              <ul className="quota-mini">
                {windows.map((w) => (
                  <li key={`${w.agent}-${w.label}`}>
                    <span>{agentNames[w.agent]}, {w.label}</span>
                    <Meter percent={w.usedPercent} label={`${agentNames[w.agent]} ${w.label}`} />
                    <span className="muted">
                      {t("quota.used", { n: Math.round(w.usedPercent) })}
                      {w.resetsAt ? `, ${t("quota.resets", { time: relative(w.resetsAt, lang) })}` : ""}
                    </span>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="muted"><a href="#quota">{t("quota.none")}</a></p>
            )}
          </Loaded>
        </div>
      </div>
    </Page>
  );
}
