import { ArrowsClockwise } from "@phosphor-icons/react";
import { useEffect, useState } from "react";
import { call, type UpdateItem, type Updates as UpdatesData } from "../api";
import { useApp, useLoad } from "../context";
import { Button, Loaded, Page, Row, Warning } from "../ui";

const keyOf = (u: UpdateItem) => `${u.kind}:${u.id}`;

export default function Updates() {
  const { t, confirm, notify, explain, finished } = useApp();
  const updates = useLoad<UpdatesData>("updates_check", undefined, [finished]);
  const [off, setOff] = useState<string[]>([]);
  useEffect(() => setOff([]), [updates.data]);

  const items = updates.data?.items ?? [];
  const chosen = items.filter((u) => !off.includes(keyOf(u)));

  const apply = async () => {
    const yes = await confirm({
      title: t("updates.apply", { n: chosen.length }),
      body: t("updates.confirm", { n: chosen.length }),
      command: chosen.map((u) => `${u.name}  ${u.current} → ${u.latest}`).join("\n"),
    });
    if (yes) await call("updates_apply", { items: chosen }).catch((e) => notify(explain(e), true));
  };

  return (
    <Page
      title={t("nav.updates")}
      lead={t("updates.lead")}
      actions={
        <>
          <Button icon={<ArrowsClockwise size={15} />} disabled={updates.loading} onClick={() => void updates.reload()}>
            {updates.loading ? t("updates.checking") : t("updates.check")}
          </Button>
          <Button variant="primary" disabled={!chosen.length || updates.loading} onClick={() => void apply()}>{t("updates.apply", { n: chosen.length })}</Button>
        </>
      }
    >
      <Loaded {...updates} ready={!!updates.data}>
        {updates.data?.errors.map((e) => <Warning key={e}>{e}</Warning>)}
        {items.length === 0 && <p className="empty muted">{t("updates.none")}</p>}
        {items.length > 0 && (
          <label className="check">
            <input type="checkbox" checked={off.length === 0} onChange={(e) => setOff(e.target.checked ? [] : items.map(keyOf))} />
            {t("updates.selectAll")}
          </label>
        )}
        <ul className="rows">
          {items.map((u) => (
            <Row
              key={keyOf(u)}
              title={
                <>
                  <input type="checkbox" aria-label={u.name} checked={!off.includes(keyOf(u))} onChange={(e) => setOff(e.target.checked ? off.filter((k) => k !== keyOf(u)) : [...off, keyOf(u)])} />
                  {u.name}
                  <span className="tag">{t(`updates.${u.kind}`)}</span>
                </>
              }
              meta={<span className="mono">{u.current} → {u.latest}</span>}
            />
          ))}
        </ul>
      </Loaded>
    </Page>
  );
}
