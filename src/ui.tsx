import { ArrowsClockwise, MagnifyingGlass, Warning as WarningIcon, X } from "@phosphor-icons/react";
import { useEffect, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import { useApp } from "./context";

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & { variant?: "primary" | "plain" | "quiet"; icon?: ReactNode };

export function Button({ variant = "plain", icon, children, className = "", ...props }: ButtonProps) {
  return (
    <button type="button" className={`button ${variant} ${className}`} {...props}>
      {icon}
      {children}
    </button>
  );
}

export function Page({ title, lead, actions, children }: { title: string; lead: string; actions?: ReactNode; children: ReactNode }) {
  return (
    <section className="page">
      <header className="page-head">
        <div>
          <h1>{title}</h1>
          <p className="muted">{lead}</p>
        </div>
        {actions && <div className="actions">{actions}</div>}
      </header>
      {children}
    </section>
  );
}

export function Tabs<T extends string>({ value, options, onChange }: { value: T; options: [T, string][]; onChange: (v: T) => void }) {
  return (
    <div className="tabs" role="tablist">
      {options.map(([key, label]) => (
        <button type="button" role="tab" aria-selected={key === value} key={key} onClick={() => onChange(key)}>
          {label}
        </button>
      ))}
    </div>
  );
}

export function SearchBox({ value, onChange, placeholder, className = "" }: { value: string; onChange: (v: string) => void; placeholder: string; className?: string }) {
  return (
    <label className={`search ${className}`}>
      <MagnifyingGlass size={16} aria-hidden />
      <input value={value} onChange={(e) => onChange(e.target.value)} placeholder={placeholder} aria-label={placeholder} />
    </label>
  );
}

export function Categories({ value, options, onChange }: { value: string; options: [string, string, number][]; onChange: (v: string) => void }) {
  return (
    <nav className="categories">
      {options.map(([key, label, count]) => (
        <button type="button" key={key} aria-current={key === value} onClick={() => onChange(key)}>
          <span>{label}</span>
          <small>{count}</small>
        </button>
      ))}
    </nav>
  );
}

export function Row({ title, meta, children, actions }: { title: ReactNode; meta?: ReactNode; children?: ReactNode; actions?: ReactNode }) {
  return (
    <li className="row">
      <div className="row-main">
        <div className="row-title">{title}</div>
        {meta && <div className="row-meta muted">{meta}</div>}
        {children}
      </div>
      {actions && <div className="actions">{actions}</div>}
    </li>
  );
}

const hue = (s: string) => [...s].reduce((n, c) => (n + c.charCodeAt(0)) % 5, 0);

const picture = (account: string, size: number) =>
  account.startsWith("https://") ? account : `https://github.com/${account}.png?size=${size * 2}`;

export function Logo({ name, account, size = 44 }: { name: string; account?: string | null; size?: number }) {
  const [failed, setFailed] = useState(false);
  const letters = name.replace(/[^\p{L}\p{N} ]/gu, " ").trim().split(/\s+/).slice(0, 2).map((w) => w[0]).join("");
  return (
    <span className="logo" data-tone={hue(name)} style={{ width: size, height: size, fontSize: size * 0.38 }} aria-hidden>
      <span>{letters.toUpperCase()}</span>
      {account && !failed && (
        <img src={picture(account, size)} alt="" loading="lazy" referrerPolicy="no-referrer" onLoad={(e) => e.currentTarget.classList.add("ready")} onError={() => setFailed(true)} />
      )}
    </span>
  );
}

export function Chip({ on, children, ...props }: ButtonHTMLAttributes<HTMLButtonElement> & { on: boolean }) {
  return (
    <button type="button" className="chip" aria-pressed={on} {...props}>
      {children}
    </button>
  );
}

export function Warning({ children }: { children: ReactNode }) {
  return (
    <p className="warning" role="alert">
      <WarningIcon size={17} weight="fill" aria-hidden />
      <span>{children}</span>
    </p>
  );
}

export const Skeleton = () => (
  <div className="grid" aria-hidden>
    {Array.from({ length: 9 }, (_, i) => <div className="card skeleton" key={i} />)}
  </div>
);

export function Loaded({ loading, error, ready, reload, children }: { loading: boolean; error: string | null; ready: boolean; reload: () => void; children: ReactNode }) {
  const { t, explain } = useApp();
  if (error)
    return (
      <div className="empty">
        <Warning>{explain(error)}</Warning>
        <Button icon={<ArrowsClockwise size={15} />} onClick={reload}>{t("common.retry")}</Button>
      </div>
    );
  if (!ready) return loading ? <div role="status" aria-label={t("common.loading")}><Skeleton /></div> : null;
  return <>{children}</>;
}

export function Modal({ title, onClose, children, footer, wide }: { title: ReactNode; onClose: () => void; children: ReactNode; footer?: ReactNode; wide?: boolean }) {
  const { t } = useApp();
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (!ref.current?.open) ref.current?.showModal();
  }, []);
  return (
    <dialog ref={ref} className={`modal ${wide ? "wide" : ""}`} onCancel={(e) => { e.preventDefault(); onClose(); }}>
      <header>
        <h2>{title}</h2>
        <button type="button" className="icon-button" aria-label={t("common.close")} onClick={onClose}>
          <X size={18} />
        </button>
      </header>
      <div className="modal-body">{children}</div>
      {footer && <footer>{footer}</footer>}
    </dialog>
  );
}

export function Meter({ percent, label }: { percent: number; label: string }) {
  const filled = Math.round(Math.min(100, Math.max(0, percent)) / 5);
  return (
    <div className="meter" role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(percent)}>
      {Array.from({ length: 20 }, (_, i) => (
        <span key={i} data-on={i < filled} data-high={percent >= 80} style={{ animationDelay: `${i * 18}ms` }} />
      ))}
    </div>
  );
}
