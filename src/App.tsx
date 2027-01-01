import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { ArrowsClockwise, Brain, ChatCircleDots, Cpu, FileMagnifyingGlass, Scroll, Gauge, GearSix, PlugsConnected, PuzzlePiece, SquaresFour, Storefront, X } from "@phosphor-icons/react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { call, type AppInfo, type Job, type Settings, type TriageReport } from "./api";
import { AppContext, explainError, useApp, type App as AppValue, type Chat as ChatState, type ConfirmOptions } from "./context";
import { pickLanguage, translator, type Key } from "./i18n";
import Chat from "./pages/Chat";
import Memory from "./pages/Memory";
import Prompts from "./pages/Prompts";
import Triage from "./pages/Triage";
import Updates from "./pages/Updates";
import Models from "./pages/Models";
import Overview from "./pages/Overview";
import Plugins from "./pages/Plugins";
import Pool from "./pages/Pool";
import Quota from "./pages/Quota";
import SettingsPage from "./pages/Settings";
import Store from "./pages/Store";
import Titlebar from "./Titlebar";
import ContextMenu from "./ContextMenu";
import Backdrop from "./Backdrop";
import Prereqs from "./Prereqs";
import { Button, Modal } from "./ui";

const routes = [
  ["overview", SquaresFour, Overview],
  ["triage", FileMagnifyingGlass, Triage],
  ["store", Storefront, Store],
  ["models", Cpu, Models],
  ["chat", ChatCircleDots, Chat],
  ["prompts", Scroll, Prompts],
  ["pool", PlugsConnected, Pool],
  ["plugins", PuzzlePiece, Plugins],
  ["memory", Brain, Memory],
  ["quota", Gauge, Quota],
  ["updates", ArrowsClockwise, Updates],
  ["settings", GearSix, SettingsPage],
] as const;

type Route = (typeof routes)[number][0];

const routeFromHash = (): Route => routes.find(([id]) => `#${id}` === location.hash)?.[0] ?? "overview";

function JobDock() {
  const { t, jobs } = useApp();
  const [open, setOpen] = useState<number | null>(null);
  const [hidden, setHidden] = useState<number[]>([]);
  const shown = jobs.filter((j) => !hidden.includes(j.id));
  if (!shown.length) return null;
  const finished = shown.filter((j) => j.status !== "running");
  return (
    <aside className="dock" aria-label={t("jobs.title")} aria-live="polite">
      <header>
        <strong>{t("jobs.title")}</strong>
        {finished.length > 0 && (
          <Button variant="quiet" onClick={() => setHidden([...hidden, ...finished.map((j) => j.id)])}>{t("jobs.clear")}</Button>
        )}
      </header>
      <ul>
        {shown.map((job) => (
          <li key={job.id}>
            <div className="job-line">
              <button type="button" className="job-title" aria-expanded={open === job.id} onClick={() => setOpen(open === job.id ? null : job.id)}>
                {job.title}
              </button>
              <span className={`status ${job.status}`}>{t(`jobs.${job.status}` as Key)}</span>
              {job.status === "running" && (
                <button type="button" className="icon-button" aria-label={t("jobs.cancel")} onClick={() => void call("job_cancel", { id: job.id })}>
                  <X size={14} />
                </button>
              )}
            </div>
            {job.status === "running" && job.total > 0 && <progress value={job.done} max={job.total} />}
            {(open === job.id || job.status === "failed") && job.log.length > 0 && (
              <pre className="log">{job.log.slice(job.status === "failed" && open !== job.id ? -3 : -12).join("\n")}</pre>
            )}
          </li>
        ))}
      </ul>
    </aside>
  );
}

function UpdateBanner({ update }: { update: Update }) {
  const { t, notify } = useApp();
  const [percent, setPercent] = useState<number | null>(null);
  const install = async () => {
    let total = 0;
    let done = 0;
    try {
      setPercent(0);
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") total = event.data.contentLength ?? 0;
        if (event.event === "Progress") {
          done += event.data.chunkLength;
          if (total) setPercent(Math.round((done / total) * 100));
        }
      });
      await relaunch();
    } catch (e) {
      setPercent(null);
      notify(String(e), true);
    }
  };
  return (
    <div className="banner" role="status">
      <span>{t("update.available", { version: update.version })}</span>
      {update.body && <span className="muted">{update.body.split("\n")[0]}</span>}
      {percent === null ? (
        <Button variant="primary" onClick={() => void install()}>{t("update.install")}</Button>
      ) : (
        <span>{t("update.downloading")} {percent}%</span>
      )}
    </div>
  );
}

export default function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [route, setRoute] = useState<Route>(routeFromHash);
  const [jobs, setJobs] = useState<Job[]>([]);
  const [finished, setFinished] = useState(0);
  const [toast, setToast] = useState<{ message: string; error: boolean; id: number } | null>(null);
  const [question, setQuestion] = useState<(ConfirmOptions & { resolve: (answer: false | Record<string, string>) => void }) | null>(null);
  const [fields, setFields] = useState<Record<string, string>>({});
  const [update, setUpdate] = useState<Update | null>(null);
  const [fatal, setFatal] = useState<string | null>(null);
  const [dropped, setDropped] = useState<string | null>(null);
  const [report, setReport] = useState<TriageReport | null>(null);
  const [run, setRun] = useState<{ id: string; sha256: string } | null>(null);
  const [chat, setChat] = useState<ChatState>({ messages: [], attachment: null, busy: null });

  useEffect(() => {
    Promise.all([call<AppInfo>("app_info"), call<Settings>("get_settings"), call<Job[]>("jobs_list")])
      .then(([i, s, j]) => {
        setInfo(i);
        setSettings(s);
        setJobs(j);
        if (isTauri() && s.checkUpdates && i.updatesConfigured) {
          check().then(setUpdate).catch(() => {});
        }
      })
      .catch((e) => setFatal(String(e)));
    const onHash = () => setRoute(routeFromHash());
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    const stop = listen<Job>("job", ({ payload }) => {
      setJobs((list) => [payload, ...list.filter((j) => j.id !== payload.id)].sort((a, b) => b.id - a.id));
      if (payload.status !== "running") setFinished((n) => n + 1);
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    const stop = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "drop" && payload.paths[0]) {
        setDropped(payload.paths[0]);
        location.hash = "#triage";
      }
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    const stop = listen<{ id: number; text: string }>("chat", ({ payload }) => {
      setChat((c) => {
        if (c.busy !== payload.id || !c.messages.length) return c;
        const last = c.messages[c.messages.length - 1];
        return { ...c, messages: [...c.messages.slice(0, -1), { ...last, content: last.content + payload.text }] };
      });
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);

  const lang = pickLanguage(settings?.language, navigator.languages);
  const t = useMemo(() => translator(lang), [lang]);

  useEffect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dataset.theme = settings?.theme === "light" ? "light" : "dark";
  }, [lang, settings?.theme]);

  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(null), toast.error ? 9000 : 4500);
    return () => clearTimeout(timer);
  }, [toast]);

  const notify = useCallback((message: string, error = false) => setToast({ message, error, id: Date.now() }), []);
  const confirm = useCallback(
    (options: ConfirmOptions) =>
      new Promise<false | Record<string, string>>((resolve) => {
        setFields({});
        setQuestion({ ...options, resolve });
      }),
    [],
  );

  const answer = (yes: boolean) => {
    question?.resolve(yes ? fields : false);
    setQuestion(null);
  };

  if (fatal) return <p className="empty">{fatal}</p>;
  if (!info || !settings) return null;

  const app: AppValue = {
    t,
    lang,
    info,
    settings,
    jobs,
    finished,
    dropped,
    setDropped,
    report,
    setReport,
    run,
    setRun,
    chat,
    setChat,
    notify,
    confirm,
    explain: (e) => explainError(t, e),
    save: async (patch) => {
      const next = { ...settings, ...patch };
      setSettings(next);
      try {
        await call("save_settings", { settings: next });
      } catch (e) {
        notify(String(e), true);
      }
    },
  };
  const Current = routes.find(([id]) => id === route)![2];

  return (
    <AppContext.Provider value={app}>
      <Titlebar t={t} />
      <ContextMenu t={t} />
      <Prereqs />
      <div className="shell">
        <nav className="rail">
          <ul>
            {routes.map(([id, Icon]) => (
              <li key={id}>
                <a href={`#${id}`} aria-current={id === route ? "page" : undefined}>
                  <Icon size={20} weight={id === route ? "fill" : "duotone"} aria-hidden />
                  <span>{t(`nav.${id}`)}</span>
                </a>
              </li>
            ))}
          </ul>
          <div className="version muted">v{info.version}</div>
        </nav>
        <div className="content">
          {settings.showArt && <Backdrop />}
          {update && <UpdateBanner update={update} />}
          <main>
            <div key={route} className="enter">
              <Current />
            </div>
          </main>
          <JobDock />
        </div>
      </div>

      {question && (
        <Modal
          title={question.title}
          onClose={() => answer(false)}
          footer={
            <>
              <Button onClick={() => answer(false)}>{t("common.cancel")}</Button>
              <Button variant="primary" onClick={() => answer(true)}>{question.action ?? t("common.confirm")}</Button>
            </>
          }
        >
          <div>{question.body}</div>
          {question.command && <pre className="command">{question.command}</pre>}
          {!!question.fields?.length && (
            <div className="fields">
              <strong>{t("pool.values")}</strong>
              <p className="muted">{t("pool.valuesNote")}</p>
              {question.fields.map((name) => (
                <label className="field" key={name}>
                  <span className="mono">{name}</span>
                  <input
                    type={/KEY|TOKEN|SECRET|CONNECTION/.test(name) ? "password" : "text"}
                    value={fields[name] ?? ""}
                    onChange={(e) => setFields({ ...fields, [name]: e.target.value })}
                    autoComplete="off"
                    spellCheck={false}
                  />
                </label>
              ))}
            </div>
          )}
        </Modal>
      )}

      {toast && (
        <div key={toast.id} className={`toast ${toast.error ? "error" : ""}`} role={toast.error ? "alert" : "status"}>
          {toast.error && <strong>{t("common.error")}</strong>}
          <span>{toast.message}</span>
        </div>
      )}
    </AppContext.Provider>
  );
}
