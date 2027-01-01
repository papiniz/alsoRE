import { CaretDown } from "@phosphor-icons/react";
import { useEffect, useRef, useState, type ReactNode } from "react";

export interface MenuItem {
  label: string;
  icon?: ReactNode;
  run: () => void;
}

export default function Menu({ label, icon, items }: { label: string; icon?: ReactNode; items: MenuItem[] }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !ref.current?.contains(e.target as Node)) setOpen(false);
    };
    addEventListener("pointerdown", close, true);
    addEventListener("keydown", close);
    return () => {
      removeEventListener("pointerdown", close, true);
      removeEventListener("keydown", close);
    };
  }, [open]);

  return (
    <div className="menu" ref={ref}>
      <button type="button" className="button large" aria-haspopup="menu" aria-expanded={open} disabled={!items.length} onClick={() => setOpen(!open)}>
        {icon}
        {label}
        <CaretDown size={13} weight="bold" />
      </button>
      {open && (
        <div className="menu-list" role="menu">
          {items.map((item) => (
            <button type="button" role="menuitem" key={item.label} onClick={() => { setOpen(false); item.run(); }}>
              {item.icon}
              {item.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
