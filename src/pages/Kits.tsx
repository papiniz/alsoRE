import { DownloadSimple, Package } from "@phosphor-icons/react";
import { useState } from "react";
import { agentNames, allAgents, call, type AgentId, type AgentInfo, type Kit, type StoreApp, type ToolPlugin } from "../api";
import { useApp, useLoad } from "../context";
import { Button, Chip, Loaded, Modal } from "../ui";

type Group = "apps" | "plugins" | "mcp" | "skills";
const groups: [Group, "store.apps" | "store.plugins" | "pool.servers" | "pool.skills"][] = [
  ["apps", "store.apps"],
  ["plugins", "store.plugins"],
  ["mcp", "pool.servers"],
  ["skills", "pool.skills"],
];

function KitModal({ kit, apps, plugins, onClose }: { kit: Kit; apps: StoreApp[]; plugins: ToolPlugin[]; onClose: () => void }) {
  const { t, lang, notify, explain } = useApp();
  const agents = useLoad<AgentInfo[]>("agents_list");
  const detected = allAgents.filter((id) => agents.data?.find((a) => a.id === id)?.installed);
  const [off, setOff] = useState<string[]>([]);
  const [skipped, setSkipped] = useState<AgentId[]>([]);
  const chosen = detected.filter((a) => !skipped.includes(a));

  const label = (group: Group, id: string) =>
    (group === "apps" ? apps.find((a) => a.id === id)?.name : group === "plugins" ? plugins.find((p) => p.id === id)?.name : undefined) ?? id;
  const picked = (group: Group) => kit[group].filter((id) => !off.includes(`${group}:${id}`));

  const install = async () => {
    const pick = (id: string) => ({ id, agents: chosen, throughGateway: true });
    const selection = {
      apps: picked("apps"),
      plugins: picked("plugins"),
      mcp: chosen.length ? picked("mcp").map(pick) : [],
      skills: chosen.length ? picked("skills").map(pick) : [],
    };
    try {
      await call("bundle_install", { title: kit.name[lang] ?? kit.name.en, selection });
      onClose();
    } catch (e) {
      notify(explain(e), true);
    }
  };

  return (
    <Modal
      wide
      title={kit.name[lang] ?? kit.name.en}
      onClose={onClose}
      footer={<Button variant="primary" icon={<DownloadSimple size={15} />} onClick={() => void install()}>{t("kits.install")}</Button>}
    >
      <p className="muted">{t("kits.choose")}</p>
      {groups.filter(([g]) => kit[g].length > 0).map(([group, title]) => (
        <section key={group}>
          <h3 className="kit-group">{t(title)}</h3>
          <div className="kit-items">
            {kit[group].map((id) => {
              const key = `${group}:${id}`;
              return (
                <label className="check" key={key}>
                  <input type="checkbox" checked={!off.includes(key)} onChange={(e) => setOff(e.target.checked ? off.filter((k) => k !== key) : [...off, key])} />
                  {label(group, id)}
                </label>
              );
            })}
          </div>
        </section>
      ))}
      {kit.mcp.length + kit.skills.length > 0 && (
        <>
          <h3 className="kit-group">{t("kits.agents")}</h3>
          <div className="chips">
            {detected.map((a) => (
              <Chip key={a} on={!skipped.includes(a)} onClick={() => setSkipped(skipped.includes(a) ? skipped.filter((x) => x !== a) : [...skipped, a])}>
                {agentNames[a]}
              </Chip>
            ))}
          </div>
        </>
      )}
      <p className="muted note">{t("kits.note")}</p>
    </Modal>
  );
}

export default function Kits({ apps, plugins }: { apps: StoreApp[]; plugins: ToolPlugin[] }) {
  const { t, lang } = useApp();
  const kits = useLoad<Kit[]>("kits_list");
  const [open, setOpen] = useState<Kit | null>(null);
  return (
    <Loaded {...kits} ready={!!kits.data}>
      <div className="grid kits">
        {kits.data?.map((kit, i) => (
          <article className="card" key={kit.id} style={{ "--i": i } as React.CSSProperties}>
            <header>
              <span className="logo" data-tone={i % 2 ? "1" : "0"} style={{ width: 44, height: 44 }} aria-hidden><Package size={24} weight="duotone" /></span>
              <div><h3>{kit.name[lang] ?? kit.name.en}</h3></div>
            </header>
            <p>{kit.description[lang] ?? kit.description.en}</p>
            <p className="muted small">{t("kits.counts", { apps: kit.apps.length, plugins: kit.plugins.length, mcp: kit.mcp.length, skills: kit.skills.length })}</p>
            <footer>
              <span className="grow" />
              <Button variant="primary" onClick={() => setOpen(kit)}>{t("kits.install")}</Button>
            </footer>
          </article>
        ))}
      </div>
      {open && <KitModal kit={open} apps={apps} plugins={plugins} onClose={() => setOpen(null)} />}
    </Loaded>
  );
}
