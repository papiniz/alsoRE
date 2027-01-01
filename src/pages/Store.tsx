import { ArrowSquareOut, DownloadSimple, Play, PuzzlePiece, Trash } from "@phosphor-icons/react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useDeferredValue, useEffect, useState } from "react";
import { call, type Details, type Package, type Store as StoreData, type StoreApp, type ToolPlugins } from "../api";
import { useApp, useLoad } from "../context";
import { locales, type Key } from "../i18n";
import { Button, Categories, Loaded, Logo, Modal, Page, SearchBox, Tabs, Warning } from "../ui";
import Kits from "./Kits";
import ToolPluginList, { hostNames, hostOf } from "./ToolPluginList";

const ORDER = ["disasm", "debuggers", "pe", "hex", "network", "forensics", "security", "system", "vm", "agent", "models", "language", "compiler", "editor", "vcs", "devtool"];
const PAGE = 60;

const label = (t: (k: Key) => string, category: string) => {
  const key = `store.${category}`;
  return key in locales.en ? t(key as Key) : category;
};

const fromPackage = (p: Package, installed: Set<string>): StoreApp => ({
  id: `winget:${p.id}`,
  name: p.name,
  category: "winget",
  winget: p.id,
  github: null,
  homepage: null,
  icon: null,
  description: {},
  tag: null,
  installed: installed.has(p.id),
  path: null,
});

function useActions(wingetAvailable: boolean) {
  const { t, confirm, notify, explain, jobs } = useApp();
  const run = (command: string, args?: Record<string, unknown>) => call(command, args).catch((e) => notify(explain(e), true));
  return {
    run,
    busy: (id: string) => jobs.some((j) => j.key === `app:${id}` && j.status === "running"),
    blocked: (app: StoreApp) => !!app.winget && !wingetAvailable,
    install: async (app: StoreApp) => {
      const yes = await confirm({
        title: t("store.confirmInstall", { name: app.name }),
        body: app.winget ? t("store.confirmInstallBody") : t("store.confirmGithub", { repo: app.github?.repo ?? "" }),
        command: app.winget ? `winget install --id ${app.winget} --exact` : undefined,
        action: t("common.install"),
      });
      if (yes) await run("store_install", { id: app.id });
    },
    uninstall: async (app: StoreApp) => {
      const yes = await confirm({
        title: t("store.confirmUninstall", { name: app.name }),
        body: "",
        command: app.winget ? `winget uninstall --id ${app.winget} --exact` : (app.path ?? undefined),
        action: t("common.uninstall"),
      });
      if (yes) await run("store_uninstall", { id: app.id });
    },
  };
}

type Actions = ReturnType<typeof useActions>;

function AppButtons({ app, actions }: { app: StoreApp; actions: Actions }) {
  const { t } = useApp();
  if (app.tag === "paid")
    return app.homepage ? <Button onClick={() => void openUrl(app.homepage!)}>{t("common.open")}</Button> : null;
  return app.installed ? (
    <>
      {app.id === "ghidra" && (
        <Button variant="primary" icon={<Play size={15} weight="fill" />} onClick={() => void actions.run("store_launch", { id: app.id })}>{t("store.launch")}</Button>
      )}
      <Button icon={<Trash size={15} />} disabled={actions.busy(app.id)} onClick={() => void actions.uninstall(app)}>{t("common.uninstall")}</Button>
    </>
  ) : (
    <Button variant="primary" icon={<DownloadSimple size={15} weight="bold" />} disabled={actions.busy(app.id) || actions.blocked(app)} onClick={() => void actions.install(app)}>
      {t("common.install")}
    </Button>
  );
}

function AppCard({ app, index, plugins, onOpen, actions }: { app: StoreApp; index: number; plugins: number; onOpen: () => void; actions: Actions }) {
  const { t, lang } = useApp();
  return (
    <article className="card" style={{ "--i": Math.min(index % PAGE, 24) } as React.CSSProperties}>
      <button type="button" className="card-open" onClick={onOpen}>
        <Logo name={app.name} account={app.icon} />
        <span>
          <strong>{app.name}</strong>
          <span className="muted">{app.category === "winget" ? app.winget : label(t, app.category)}</span>
        </span>
      </button>
      <p>{app.description[lang] ?? app.description.en ?? app.winget}</p>
      <footer>
        {app.installed && <span className="tag on">{t("common.installed")}</span>}
        {app.tag && <span className="tag">{t(`store.${app.tag}` as Key)}</span>}
        {plugins > 0 && (
          <button type="button" className="tag plugin-count" onClick={onOpen}>
            <PuzzlePiece size={13} weight="fill" /> {plugins}
          </button>
        )}
        <span className="grow" />
        <AppButtons app={app} actions={actions} />
      </footer>
    </article>
  );
}

function AppModal({ app, tools, reloadTools, actions, onClose }: { app: StoreApp; tools: ToolPlugins | null; reloadTools: () => void; actions: Actions; onClose: () => void }) {
  const { t, lang } = useApp();
  const plugins = tools?.plugins.filter((p) => p.host === hostOf(app)) ?? [];
  const [tab, setTab] = useState<"about" | "plugins">(plugins.length ? "plugins" : "about");
  const [details, setDetails] = useState<Details | null>(null);
  useEffect(() => {
    if (app.winget) call<Details>("app_details", { id: app.id }).then(setDetails).catch(() => {});
  }, [app.id]);
  const homepage = details?.homepage ?? app.homepage;

  return (
    <Modal
      wide
      onClose={onClose}
      title={<span className="modal-title"><Logo name={app.name} account={app.icon} size={36} />{app.name}</span>}
      footer={
        <>
          {homepage && <Button icon={<ArrowSquareOut size={15} />} onClick={() => void openUrl(homepage)}>{t("common.open")}</Button>}
          <span className="grow" />
          <AppButtons app={app} actions={actions} />
        </>
      }
    >
      <Tabs value={tab} onChange={setTab} options={[["about", t("store.about")], ["plugins", `${t("store.plugins")} (${plugins.length})`]]} />
      {tab === "about" ? (
        <div className="enter">
          <p className="about">{details?.description ?? app.description[lang] ?? app.description.en}</p>
          <dl className="listing">
            {details?.publisher && <div><dt>{t("store.publisher")}</dt><dd>{details.publisher}</dd></div>}
            {details?.license && <div><dt>{t("store.license")}</dt><dd>{details.license}</dd></div>}
            {details?.version && <div><dt>{t("store.version")}</dt><dd>{details.version}</dd></div>}
            <div><dt>ID</dt><dd className="mono">{app.winget ?? app.github?.repo ?? app.id}</dd></div>
            {app.path && <div><dt>{t("common.installed")}</dt><dd className="mono">{app.path}</dd></div>}
          </dl>
        </div>
      ) : plugins.length && tools ? (
        <div className="enter"><ToolPluginList data={tools} plugins={plugins} reload={reloadTools} /></div>
      ) : (
        <p className="empty muted">{t("store.noPlugins")}</p>
      )}
    </Modal>
  );
}

export default function Store() {
  const { t, lang, confirm, notify, explain, finished } = useApp();
  const store = useLoad<StoreData>("store_list", undefined, [finished]);
  const tools = useLoad<ToolPlugins>("tool_plugins", undefined, [finished]);
  const [view, setView] = useState<"apps" | "plugins" | "kits">("apps");
  const [category, setCategory] = useState("all");
  const [host, setHost] = useState("all");
  const [query, setQuery] = useState("");
  const [onlyInstalled, setOnlyInstalled] = useState(false);
  const [limit, setLimit] = useState(PAGE);
  const [selected, setSelected] = useState<string | null>(null);
  const [packages, setPackages] = useState<Package[]>([]);
  const search = useDeferredValue(query.trim().toLowerCase());
  const actions = useActions(!!store.data?.winget);

  useEffect(() => setLimit(PAGE), [category, search, onlyInstalled]);

  useEffect(() => {
    if (search.length < 2) return setPackages([]);
    const timer = setTimeout(() => {
      call<Package[]>("winget_search", { query: search }).then(setPackages).catch(() => setPackages([]));
    }, 300);
    return () => clearTimeout(timer);
  }, [search]);

  const bootstrap = async () => {
    if (await confirm({ title: t("store.wingetInstall"), body: t("store.confirmWinget"), action: t("common.install") })) {
      await call("winget_bootstrap").catch((e) => notify(explain(e), true));
    }
  };

  const all = store.data?.apps ?? [];
  const matches = (a: StoreApp) =>
    !search || `${a.name} ${a.winget ?? ""} ${a.description[lang] ?? ""} ${a.description.en ?? ""}`.toLowerCase().includes(search);
  const pool = all.filter((a) => matches(a) && (!onlyInstalled || a.installed));
  const apps = pool.filter((a) => category === "all" || a.category === category);
  const listed = new Set(all.map((a) => a.winget));
  const installedIds = new Set(store.data?.installed_ids);
  const more = onlyInstalled || category !== "all" ? [] : packages.filter((p) => !listed.has(p.id)).map((p) => fromPackage(p, installedIds));
  const count = (host: string | undefined) => tools.data?.plugins.filter((p) => p.host === host).length ?? 0;
  const current = selected ? [...all, ...more].find((a) => a.id === selected) : null;
  const shownPlugins = tools.data?.plugins.filter(
    (p) => (host === "all" || p.host === host) && (!search || `${p.name} ${p.description[lang] ?? ""}`.toLowerCase().includes(search)),
  );

  return (
    <Page
      title={t("nav.store")}
      lead={t("store.lead")}
      actions={<SearchBox className="wide" value={query} onChange={setQuery} placeholder={t("store.searchPlaceholder")} />}
    >
      <div className="toolbar">
        <Tabs value={view} onChange={setView} options={[["apps", store.data ? `${t("store.apps")} (${all.length})` : t("store.apps")], ["plugins", `${t("store.plugins")} (${tools.data?.plugins.length ?? 0})`], ["kits", t("store.kits")]]} />
        <span className="grow" />
        {view === "apps" && (
          <label className="check">
            <input type="checkbox" checked={onlyInstalled} onChange={(e) => setOnlyInstalled(e.target.checked)} />
            {t("store.installedOnly")}
          </label>
        )}
      </div>

      {view === "kits" ? (
        <Kits apps={all} plugins={tools.data?.plugins ?? []} />
      ) : view === "apps" ? (
        <Loaded {...store} ready={!!store.data}>
          {store.data && !store.data.winget && (
            <div className="notice">
              <Warning>{t("store.wingetMissing")}</Warning>
              <Button variant="primary" onClick={() => void bootstrap()}>{t("store.wingetInstall")}</Button>
            </div>
          )}
          {store.data?.error && <Warning>{store.data.error}</Warning>}
          <div className="browse">
            <Categories
              value={category}
              onChange={setCategory}
              options={[["all", t("store.all"), pool.length], ...ORDER.map((c) => [c, label(t, c), pool.filter((a) => a.category === c).length] as [string, string, number])]}
            />
            <div>
              {apps.length === 0 && more.length === 0 && <p className="empty muted">{t("store.empty")}</p>}
              <div className="grid" key={category}>
                {apps.slice(0, limit).map((a, i) => (
                  <AppCard key={a.id} app={a} index={i} plugins={count(hostOf(a))} actions={actions} onOpen={() => setSelected(a.id)} />
                ))}
              </div>
              {apps.length > limit && (
                <div className="more"><Button onClick={() => setLimit(limit + PAGE)}>{t("store.showMore")} ({apps.length - limit})</Button></div>
              )}
              {more.length > 0 && (
                <>
                  <h2>{t("store.wingetResults")}</h2>
                  <div className="grid">
                    {more.map((a, i) => <AppCard key={a.id} app={a} index={i} plugins={0} actions={actions} onOpen={() => setSelected(a.id)} />)}
                  </div>
                </>
              )}
            </div>
          </div>
        </Loaded>
      ) : (
        <Loaded {...tools} ready={!!tools.data}>
          <div className="browse">
            <Categories
              value={host}
              onChange={setHost}
              options={[["all", t("store.all"), tools.data?.plugins.length ?? 0], ...(Object.keys(hostNames) as (keyof typeof hostNames)[]).map((h) => [h, hostNames[h], count(h)] as [string, string, number])]}
            />
            <div key={host}>
              {tools.data && shownPlugins && <ToolPluginList data={tools.data} plugins={shownPlugins} reload={() => void tools.reload()} />}
            </div>
          </div>
        </Loaded>
      )}

      {current && <AppModal app={current} tools={tools.data} reloadTools={() => void tools.reload()} actions={actions} onClose={() => setSelected(null)} />}
    </Page>
  );
}
