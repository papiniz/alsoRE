import { ArrowSquareOut, DownloadSimple, Trash } from "@phosphor-icons/react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useState } from "react";
import { call, type ToolPlugin, type ToolPlugins } from "../api";
import { useApp } from "../context";
import { Button, Logo, Warning } from "../ui";

export const hostNames = {
  x64dbg: "x64dbg",
  ida: "IDA Pro",
  ghidra: "Ghidra",
  binja: "Binary Ninja",
  burp: "Burp Suite",
  imhex: "ImHex",
  cutter: "Cutter",
} as const;

export const hostOf = (app: { id: string; winget: string | null }): string | undefined =>
  ({
    ghidra: "ghidra",
    "ida-pro": "ida",
    "Hex-Rays.IDA.Free": "ida",
    "x64dbg.x64dbg": "x64dbg",
    "Vector35.BinaryNinja": "binja",
    "PortSwigger.BurpSuite.Community": "burp",
    "PortSwigger.BurpSuite.Professional": "burp",
    "WerWolv.ImHex": "imhex",
    "Rizin.Cutter": "cutter",
  })[app.winget ?? app.id];

const PAGE = 48;
const burpAccount = "PortSwigger";

export default function ToolPluginList({ data, plugins, reload }: { data: ToolPlugins; plugins: ToolPlugin[]; reload: () => void }) {
  const { t, lang, confirm, notify, explain, jobs } = useApp();
  const [limit, setLimit] = useState(PAGE);
  const [category, setCategory] = useState("");
  const first = plugins[0]?.id;
  useEffect(() => setLimit(PAGE), [first, category]);

  const categories = [...new Set(plugins.map((p) => p.category).filter(Boolean) as string[])].sort();
  const chosen = categories.includes(category) ? category : "";
  const filtered = plugins
    .filter((p) => !chosen || p.category === chosen)
    .sort((a, b) => Number(!!data.installed[b.id]) - Number(!!data.installed[a.id]));

  const install = async (p: ToolPlugin) => {
    const dir = data.hosts[p.host]?.dir;
    const yes = await confirm({
      title: p.name,
      body: (
        <>
          <p>{p.mode === "bapp" ? t("tool.confirmBapp", { name: p.name }) : t("tool.confirm", { name: p.name, repo: p.repo })}</p>
          {p.note && <Warning>{p.note[lang] ?? p.note.en}</Warning>}
        </>
      ),
      command: dir ?? undefined,
      action: t("common.install"),
    });
    if (yes) await call("tool_plugin_install", { id: p.id }).catch((e) => notify(explain(e), true));
  };

  const remove = async (p: ToolPlugin) => {
    await call("tool_plugin_remove", { id: p.id }).catch((e) => notify(explain(e), true));
    reload();
  };

  const page = filtered.slice(0, limit);
  const missingHosts = [...new Set(page.filter((p) => p.mode !== "guide").map((p) => p.host))].filter((h) => !data.hosts[h]?.found);
  const link = (p: ToolPlugin) => p.homepage ?? (p.repo ? `https://github.com/${p.repo}` : null);

  return (
    <>
      {missingHosts.map((h) => <Warning key={h}>{t("tool.notFound", { host: hostNames[h] })}</Warning>)}
      {categories.length > 1 && (
        <div className="toolbar">
          <label className="select">
            {t("tool.category")}
            <select value={chosen} onChange={(e) => setCategory(e.target.value)}>
              <option value="">{t("cat.all")}</option>
              {categories.map((c) => <option key={c} value={c}>{c}</option>)}
            </select>
          </label>
        </div>
      )}
      <div className="grid">
        {page.map((p, i) => {
          const installed = data.installed[p.id];
          const busy = jobs.some((j) => j.key === `plugin:${p.id}` && j.status === "running");
          const url = link(p);
          return (
            <article className="card" key={p.id} style={{ "--i": Math.min(i % PAGE, 24) } as React.CSSProperties}>
              <header>
                <Logo name={p.name} account={p.host === "burp" ? burpAccount : p.repo.split("/")[0] || null} />
                <div>
                  <h3>{p.name}</h3>
                  <span className="muted">
                    {[hostNames[p.host], p.category, p.ida && `IDA ${p.ida}`].filter(Boolean).join(", ")}
                  </span>
                </div>
              </header>
              <p>{p.description[lang] ?? p.description.en}</p>
              <footer>
                {installed && <span className="tag on">{t("common.installed")} {installed.version}</span>}
                <span className="grow" />
                {url && (
                  <Button variant="quiet" aria-label={`${t("common.open")}: ${p.name}`} title={t("common.open")} onClick={() => void openUrl(url)}>
                    <ArrowSquareOut size={17} />
                  </Button>
                )}
                {p.mode === "guide" ? (
                  url && <Button onClick={() => void openUrl(`${url}#readme`)}>{t("tool.guide")}</Button>
                ) : installed ? (
                  <Button icon={<Trash size={15} />} onClick={() => void remove(p)}>{t("common.remove")}</Button>
                ) : (
                  <Button variant="primary" icon={<DownloadSimple size={15} />} disabled={busy || !data.hosts[p.host]?.found} onClick={() => void install(p)}>
                    {p.mode === "bapp" ? t("models.download") : t("common.install")}
                  </Button>
                )}
              </footer>
            </article>
          );
        })}
      </div>
      {filtered.length > limit && (
        <div className="more">
          <span className="muted">{t("pool.showing", { shown: page.length, total: filtered.length })}</span>
          <Button onClick={() => setLimit(limit + PAGE)}>{t("store.showMore")}</Button>
        </div>
      )}
    </>
  );
}
