import { agentNames, call, type AgentId, type Outcome, type Plugins as PluginsData } from "../api";
import { useApp, useLoad } from "../context";
import { Button, Loaded, Logo, Page, Row } from "../ui";

const accounts: Record<string, string> = { "claude-code": "anthropics", codex: "openai", opencode: "anomalyco", antigravity: "google-antigravity", "antigravity-ide": "google-antigravity", freepi: "freepi", "freepi-desktop": "freepi" };

export default function Plugins() {
  const { t, confirm, notify, explain, finished } = useApp();
  const status = useLoad<PluginsData>("plugins_status", undefined, [finished]);

  const apply = async (agent: AgentId, installed: boolean) => {
    if (!installed && !(await confirm({ title: t("common.install"), body: t("plugins.confirm", { agent: agentNames[agent] }), action: t("common.install") }))) return;
    try {
      const outcome = await call<Outcome>(installed ? "plugin_remove" : "plugin_install", { agent });
      if (outcome?.error) notify(explain(outcome.error), true);
      else if (outcome?.skipped.length) notify(t("plugins.skipped", { list: outcome.skipped.join(", ") }), true);
      else notify(installed ? t("pool.done") : t("plugins.installed"));
    } catch (e) {
      notify(explain(e), true);
    }
    await status.reload();
  };

  return (
    <Page title={t("nav.plugins")} lead={t("plugins.lead")}>
      <Loaded {...status} ready={!!status.data}>
        <h2>{t("plugins.commands")}</h2>
        <ul className="inline-list mono">
          {status.data?.commands.map((c) => <li key={c}>/{c}</li>)}
        </ul>

        <ul className="rows">
          {status.data?.agents.map((a) => (
            <Row
              key={a.agent}
              title={
                <>
                  <Logo name={agentNames[a.agent]} account={accounts[a.agent]} size={30} />
                  {agentNames[a.agent]}
                  {a.installed && <span className="tag on">{t("common.installed")}</span>}
                </>
              }
              meta={[!a.detected && t("plugins.notDetected"), a.agent === "codex" && t("plugins.codexNote")].filter(Boolean).join(" / ")}
              actions={
                <Button variant={a.installed ? "plain" : "primary"} disabled={!a.detected && !a.installed} onClick={() => void apply(a.agent, a.installed)}>
                  {a.installed ? t("common.remove") : t("common.install")}
                </Button>
              }
            />
          ))}
        </ul>

        <h2>{t("plugins.ide")}</h2>
        <p className="muted note">{t("plugins.ideNote")}</p>
        <ul className="rows">
          {status.data?.ides.map((ide) => (
            <Row
              key={ide.id}
              title={ide.name}
              meta={ide.found ? undefined : t("plugins.ideMissing")}
              actions={
                <Button disabled={!ide.found} onClick={() => void call("vsix_install", { ide: ide.id }).catch((e) => notify(explain(e), true))}>
                  {t("plugins.ideInstall")}
                </Button>
              }
            />
          ))}
        </ul>
      </Loaded>
    </Page>
  );
}
