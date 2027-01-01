import { open } from "@tauri-apps/plugin-dialog";
import Backup from "./Backup";
import { relaunch } from "@tauri-apps/plugin-process";
import { check } from "@tauri-apps/plugin-updater";
import { FolderPlus, Trash } from "@phosphor-icons/react";
import { useState } from "react";
import { call, type ToolPlugins } from "../api";
import { useApp, useLoad } from "../context";
import { languageNames, type Lang } from "../i18n";
import { Button, Page, Tabs } from "../ui";

export default function Settings() {
  const { t, lang, settings, save, notify, explain, info, confirm } = useApp();
  const token = useLoad<boolean>("hf_token_has");
  const tools = useLoad<ToolPlugins>("tool_plugins", undefined, [JSON.stringify(settings.toolDirs)]);
  const [value, setValue] = useState("");
  const vt = useLoad<boolean>("vt_key_has");
  const [vtKey, setVtKey] = useState("");

  const storeVtKey = async (key: string) => {
    try {
      await call("vt_key_set", { key });
      setVtKey("");
      await vt.reload();
    } catch (e) {
      notify(explain(e), true);
    }
  };
  const [checking, setChecking] = useState(false);

  const folder = async (then: (path: string) => void) => {
    const path = await open({ directory: true });
    if (typeof path === "string") then(path);
  };

  const storeToken = async (next: string) => {
    try {
      await call("hf_token_set", { token: next });
      setValue("");
      await token.reload();
    } catch (e) {
      notify(explain(e), true);
    }
  };

  const checkUpdates = async () => {
    if (!info.updatesConfigured) return notify(t("settings.notConfigured"));
    setChecking(true);
    try {
      const update = await check();
      if (!update) notify(t("settings.upToDate"));
      else if (await confirm({ title: t("update.available", { version: update.version }), body: update.body ?? "", action: t("update.install") })) {
        notify(t("update.downloading"));
        await update.downloadAndInstall();
        await relaunch();
      }
    } catch (e) {
      notify(explain(e), true);
    } finally {
      setChecking(false);
    }
  };

  return (
    <Page title={t("nav.settings")} lead={t("settings.lead")}>
      <div className="settings">
        <h2>{t("settings.language")}</h2>
        <Tabs value={lang} onChange={(l) => void save({ language: l })} options={(Object.keys(languageNames) as Lang[]).map((l) => [l, languageNames[l]])} />

        <h2>{t("settings.theme")}</h2>
        <Tabs value={settings.theme === "light" ? "light" : "dark"} onChange={(theme) => void save({ theme })} options={[["dark", t("settings.dark")], ["light", t("settings.light")]]} />

        <label className="check">
          <input type="checkbox" checked={settings.showArt} onChange={(e) => void save({ showArt: e.target.checked })} />
          {t("settings.art")}
        </label>

        <h2>VirusTotal</h2>
        <p className="muted note">{t("settings.vtNote")}</p>
        <div className="actions">
          <input type="password" value={vtKey} onChange={(e) => setVtKey(e.target.value)} placeholder="API key" aria-label="VirusTotal API key" autoComplete="off" />
          <Button disabled={!vtKey.trim()} onClick={() => void storeVtKey(vtKey)}>{t("common.save")}</Button>
          {vt.data && (
            <>
              <span className="muted">{t("settings.hfSaved")}</span>
              <Button variant="quiet" onClick={() => void storeVtKey("")}>{t("common.delete")}</Button>
            </>
          )}
        </div>
        <label className="check">
          <input type="checkbox" checked={settings.vtAuto} onChange={(e) => void save({ vtAuto: e.target.checked })} />
          {t("settings.vtAuto")}
        </label>

        <h2>{t("settings.downloads")}</h2>
        <p className="mono">{settings.downloadDir ?? `${t("settings.default")}: ${info.dataDir}`}</p>
        <div className="actions">
          <Button onClick={() => void folder((downloadDir) => void save({ downloadDir }))}>{t("settings.choose")}</Button>
          {settings.downloadDir && <Button variant="quiet" onClick={() => void save({ downloadDir: null })}>{t("settings.reset")}</Button>}
        </div>

        <h2>{t("settings.tools")}</h2>
        <p className="muted note">{t("settings.toolsNote")}</p>
        <ul className="rows">
          {(["x64dbg", "ida", "ghidra"] as const).map((host) => (
            <li className="row" key={host}>
              <div className="row-main">
                <strong>{{ x64dbg: "x64dbg", ida: "IDA Pro", ghidra: "Ghidra" }[host]}</strong>
                <span className="mono muted">{settings.toolDirs[host] ?? tools.data?.hosts[host]?.dir ?? t("settings.notFoundTool")}</span>
              </div>
              <div className="actions">
                <Button onClick={() => void folder((dir) => void save({ toolDirs: { ...settings.toolDirs, [host]: dir } }))}>{t("settings.choose")}</Button>
                {settings.toolDirs[host] && (
                  <Button variant="quiet" onClick={() => { const { [host]: _, ...rest } = settings.toolDirs; void save({ toolDirs: rest }); }}>{t("settings.reset")}</Button>
                )}
              </div>
            </li>
          ))}
        </ul>

        <h2>{t("settings.projects")}</h2>
        <p className="muted note">{t("settings.projectsNote")}</p>
        <ul className="rows">
          {settings.projectDirs.map((dir) => (
            <li className="row" key={dir}>
              <span className="mono row-main">{dir}</span>
              <Button variant="quiet" aria-label={`${t("common.remove")}: ${dir}`} onClick={() => void save({ projectDirs: settings.projectDirs.filter((d) => d !== dir) })}>
                <Trash size={16} />
              </Button>
            </li>
          ))}
        </ul>
        <div className="actions">
          <Button
            icon={<FolderPlus size={15} />}
            onClick={() => void folder((dir) => void save({ projectDirs: [...settings.projectDirs.filter((d) => d !== dir), dir] }))}
          >
            {t("settings.addProject")}
          </Button>
        </div>

        <h2>{t("settings.hf")}</h2>
        <p className="muted note">{t("settings.hfNote")}</p>
        <div className="actions">
          <input type="password" value={value} onChange={(e) => setValue(e.target.value)} placeholder="hf_..." aria-label={t("settings.hf")} autoComplete="off" />
          <Button disabled={!value.trim()} onClick={() => void storeToken(value)}>{t("common.save")}</Button>
          {token.data && (
            <>
              <span className="muted">{t("settings.hfSaved")}</span>
              <Button variant="quiet" onClick={() => void storeToken("")}>{t("common.delete")}</Button>
            </>
          )}
        </div>

        <Backup />

        <h2>{t("settings.updates")}</h2>
        <label className="check">
          <input type="checkbox" checked={settings.checkUpdates} onChange={(e) => void save({ checkUpdates: e.target.checked })} />
          {t("settings.autoCheck")}
        </label>
        <div className="actions">
          <Button disabled={checking} onClick={() => void checkUpdates()}>{t("settings.checkNow")}</Button>
          <span className="muted">v{info.version}</span>
        </div>

        <h2>{t("settings.dataFolder")}</h2>
        <p className="mono muted">{info.dataDir}</p>
      </div>
    </Page>
  );
}
