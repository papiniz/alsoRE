import { useEffect, useRef, useState } from "react";
import type { Translate } from "./i18n";

type Field = HTMLInputElement | HTMLTextAreaElement;

const isField = (node: EventTarget | null): node is Field =>
  node instanceof HTMLTextAreaElement ||
  (node instanceof HTMLInputElement && ["text", "password", "search", "url", "email", "number", ""].includes(node.type));

const blocked = (e: KeyboardEvent) => {
  const key = e.key.toLowerCase();
  return key === "f5" || key === "f7" || ((e.ctrlKey || e.metaKey) && ["r", "p", "u", "f", "g", "j"].includes(key));
};

function setValue(field: Field, value: string) {
  const proto = field instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(field, value);
  field.dispatchEvent(new Event("input", { bubbles: true }));
}

export default function ContextMenu({ t }: { t: Translate }) {
  const [menu, setMenu] = useState<{ x: number; y: number; field: Field | null; selection: string } | null>(null);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onContext = (e: MouseEvent) => {
      e.preventDefault();
      const field = isField(e.target) && !e.target.disabled ? e.target : null;
      const selection = field
        ? field.value.slice(field.selectionStart ?? 0, field.selectionEnd ?? 0)
        : (window.getSelection()?.toString() ?? "");
      setMenu(field || selection ? { x: e.clientX, y: e.clientY, field, selection } : null);
    };
    const onKey = (e: KeyboardEvent) => {
      if (blocked(e)) e.preventDefault();
      if (e.key === "Escape") setMenu(null);
    };
    const close = (e: Event) => {
      if (!ref.current?.contains(e.target as Node)) setMenu(null);
    };
    const dismiss = () => setMenu(null);
    addEventListener("hashchange", dismiss);
    addEventListener("blur", dismiss);
    addEventListener("contextmenu", onContext);
    addEventListener("keydown", onKey, true);
    addEventListener("pointerdown", close, true);
    addEventListener("scroll", close, true);
    return () => {
      removeEventListener("hashchange", dismiss);
      removeEventListener("blur", dismiss);
      removeEventListener("contextmenu", onContext);
      removeEventListener("keydown", onKey, true);
      removeEventListener("pointerdown", close, true);
      removeEventListener("scroll", close, true);
    };
  }, []);

  if (!menu) return null;
  const { field, selection } = menu;

  const replace = (text: string) => {
    if (!field) return;
    const start = field.selectionStart ?? field.value.length;
    const end = field.selectionEnd ?? start;
    setValue(field, field.value.slice(0, start) + text + field.value.slice(end));
    field.focus();
    field.setSelectionRange(start + text.length, start + text.length);
  };
  const run = (action: () => void | Promise<void>) => () => {
    setMenu(null);
    void action();
  };
  const secret = field instanceof HTMLInputElement && field.type === "password";

  const entries: [string, boolean, () => void | Promise<void>][] = [
    [t("menu.cut"), !!field && !field.readOnly && !!selection && !secret, async () => { await navigator.clipboard.writeText(selection); replace(""); }],
    [t("menu.copy"), !!selection && !secret, () => navigator.clipboard.writeText(selection)],
    [t("menu.paste"), !!field && !field.readOnly, async () => replace(await navigator.clipboard.readText())],
    [t("menu.selectAll"), !!field, () => { field!.focus(); field!.select(); }],
  ];

  return (
    <div
      ref={ref}
      className="context-menu"
      role="menu"
      style={{ left: Math.min(menu.x, innerWidth - 190), top: Math.min(menu.y, innerHeight - 160) }}
      onMouseDown={(e) => e.preventDefault()}
    >
      {entries.map(([label, enabled, action]) => (
        <button type="button" role="menuitem" key={label} disabled={!enabled} onClick={run(action)}>
          {label}
        </button>
      ))}
    </div>
  );
}
