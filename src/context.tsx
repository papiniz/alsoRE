import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { call, type AppInfo, type Job, type Settings, type TriageReport } from "./api";
import type { Key, Lang, Translate } from "./i18n";

export interface ConfirmOptions {
  title: string;
  body: ReactNode;
  command?: string;
  action?: string;
  danger?: boolean;
  fields?: string[];
}

export interface App {
  t: Translate;
  lang: Lang;
  info: AppInfo;
  settings: Settings;
  save: (patch: Partial<Settings>) => Promise<void>;
  confirm: (options: ConfirmOptions) => Promise<false | Record<string, string>>;
  notify: (message: string, error?: boolean) => void;
  explain: (error: unknown) => string;
  jobs: Job[];
  finished: number;
  dropped: string | null;
  setDropped: (path: string | null) => void;
  report: TriageReport | null;
  setReport: (report: TriageReport | null) => void;
  run: { id: string; sha256: string } | null;
  setRun: (run: { id: string; sha256: string } | null) => void;
  chat: Chat;
  setChat: (change: (chat: Chat) => Chat) => void;
}

export interface Chat {
  messages: { role: "user" | "assistant"; content: string }[];
  attachment: { name: string; text: string } | null;
  busy: number | null;
}

export const AppContext = createContext<App | null>(null);

export function useApp(): App {
  const app = useContext(AppContext);
  if (!app) throw new Error("missing application context");
  return app;
}

export function explainError(t: Translate, error: unknown): string {
  const message = String(error);
  const [code, ...rest] = message.split(":");
  const key = `error.${code}` as Key;
  if (code === "sandbox-disabled") return t("error.sandbox-disabled");
  if (rest.length && (code === "conflict" || code === "missing" || code === "no-matching-release")) {
    return t(key, { name: rest.join(":").trim() });
  }
  return message;
}

export function useLoad<T>(command: string, args?: Record<string, unknown>, deps: unknown[] = []) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const latest = useRef(0);
  const argsRef = useRef(args);
  argsRef.current = args;

  const reload = useCallback(async () => {
    const ticket = ++latest.current;
    setLoading(true);
    try {
      const value = await call<T>(command, argsRef.current);
      if (ticket === latest.current) {
        setData(value);
        setError(null);
      }
    } catch (e) {
      if (ticket === latest.current) setError(String(e));
    } finally {
      if (ticket === latest.current) setLoading(false);
    }
  }, [command]);

  useEffect(() => {
    void reload();
  }, [reload, ...deps]);

  return { data, error, loading, reload };
}
