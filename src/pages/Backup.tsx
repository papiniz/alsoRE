import { DownloadSimple, UploadSimple } from "@phosphor-icons/react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { agentNames, call, type SetupFile } from "../api";
import { useApp } from "../context";
import { Button, Modal } from "../ui";

export default function Backup() {
  const { t, notify, explain } = useApp();
  const [incoming, setIncoming] = useState<{ path: string; file: SetupFile } | null>(null);
  const filters = [{ name: "alsoRE", extensions: ["json"] }];

  const exportFile = async () => {
    const path = await save({ defaultPath: "alsore-setup.json", filters });
    if (!path) return;
    try {
      await call("backup_export", { path });
      notify(t("backup.exported"));
    } catch (e) {
      notify(explain(e), true);
    }
  };

  const importFile = async () => {
    const path = await open({ filters });
    if (typeof path !== "string") return;
    try {
      setIncoming({ path, file: await call<SetupFile>("backup_load", { path }) });
    } catch (e) {
      notify(explain(e), true);
    }
  };

  const apply = async () => {
    if (!incoming) return;
    try {
      await call("backup_restore_data", { path: incoming.path });
      await call("bundle_install", { title: t("backup.title"), selection: incoming.file.selection });
      setIncoming(null);
    } catch (e) {
      notify(explain(e), true);
    }
  };

  const listing = (file: SetupFile) => {
    const agents = (a: string[]) => a.map((x) => agentNames[x as keyof typeof agentNames] ?? x).join(", ");
    return [
      ...file.selection.apps.map((a) => `app     ${a}`),
      ...file.selection.plugins.map((p) => `plugin  ${p}`),
      ...file.selection.mcp.map((m) => `mcp     ${m.id} (${agents(m.agents)})`),
      ...file.selection.skills.map((s) => `skill   ${s.id} (${agents(s.agents)})`),
      ...file.customMcp.map((m) => `server  ${m.id}: ${[m.command, ...m.args].join(" ")}`),
      ...file.rules.map((r) => `rule    ${r.kind}: ${r.text}`),
    ].join("\n");
  };

  return (
    <>
      <h2>{t("backup.title")}</h2>
      <p className="muted note">{t("backup.note")}</p>
      <div className="actions">
        <Button icon={<UploadSimple size={15} />} onClick={() => void exportFile()}>{t("backup.export")}</Button>
        <Button icon={<DownloadSimple size={15} />} onClick={() => void importFile()}>{t("backup.import")}</Button>
      </div>
      {incoming && (
        <Modal
          wide
          title={t("backup.import")}
          onClose={() => setIncoming(null)}
          footer={<Button variant="primary" onClick={() => void apply()}>{t("common.install")}</Button>}
        >
          <p>{t("backup.confirm")}</p>
          <pre className="command preview">{listing(incoming.file)}</pre>
        </Modal>
      )}
    </>
  );
}
