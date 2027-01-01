import { useEffect, useState } from "react";
import { call } from "./api";
import { useApp } from "./context";
import type { Key } from "./i18n";
import { SPLASH_MS } from "./Splash";
import { Button, Modal } from "./ui";

const PROGRAMS: Record<string, { name: string; runs: string }> = {
  winget: { name: "winget", runs: "Add-AppxPackage  Microsoft.DesktopAppInstaller (github.com/microsoft/winget-cli)" },
  node: { name: "Node.js", runs: "winget install --id OpenJS.NodeJS.LTS --exact" },
  uv: { name: "uv", runs: "winget install --id astral-sh.uv --exact" },
};

const SKIP = "prereqs-skip";
const skipped = (): string[] => JSON.parse(localStorage.getItem(SKIP) ?? "[]");

export default function Prereqs() {
  const { t, notify, explain } = useApp();
  const [missing, setMissing] = useState<string[]>([]);
  const [chosen, setChosen] = useState<string[]>([]);
  const [never, setNever] = useState(false);

  useEffect(() => {
    const timer = setTimeout(() => {
      call<string[]>("prerequisites")
        .then((found) => {
          const hidden = skipped();
          if (found.every((id) => hidden.includes(id))) return;
          setMissing(found);
          setChosen(found);
        })
        .catch(() => {});
    }, SPLASH_MS);
    return () => clearTimeout(timer);
  }, []);

  if (!missing.length) return null;

  const required = (id: string) => id === "winget" && chosen.some((other) => other !== "winget");
  const close = () => {
    if (never) localStorage.setItem(SKIP, JSON.stringify([...new Set([...skipped(), ...missing])]));
    setMissing([]);
  };
  const install = async () => {
    const ids = missing.filter((id) => chosen.includes(id) || required(id));
    setMissing([]);
    try {
      await call("prerequisites_install", { ids });
      notify(t("prereq.restart"));
    } catch (e) {
      notify(explain(e), true);
    }
  };

  return (
    <Modal
      title={t("prereq.title")}
      onClose={close}
      footer={
        <>
          <label className="check grow">
            <input type="checkbox" checked={never} onChange={(e) => setNever(e.target.checked)} />
            {t("prereq.never")}
          </label>
          <Button onClick={close}>{t("prereq.later")}</Button>
          <Button variant="primary" disabled={!chosen.length} onClick={() => void install()}>{t("common.install")}</Button>
        </>
      }
    >
      <p>{t("prereq.body")}</p>
      {missing.map((id) => (
        <label className="check prereq" key={id}>
          <input
            type="checkbox"
            checked={chosen.includes(id) || required(id)}
            disabled={required(id)}
            onChange={(e) => setChosen(e.target.checked ? [...chosen, id] : chosen.filter((x) => x !== id))}
          />
          <span>
            <strong>{PROGRAMS[id]?.name ?? id}</strong>
            <span className="muted">{t(`prereq.${id}` as Key)}</span>
            <code>{PROGRAMS[id]?.runs}</code>
          </span>
        </label>
      ))}
    </Modal>
  );
}
