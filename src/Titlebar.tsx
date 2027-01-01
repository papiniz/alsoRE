import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, X } from "@phosphor-icons/react";
import brand from "../brand.json";
import logo from "../app-icon.png";
import type { Translate } from "./i18n";

export default function Titlebar({ t }: { t: Translate }) {
  const act = (action: "minimize" | "toggleMaximize" | "close") => {
    if (isTauri()) void getCurrentWindow()[action]();
  };
  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="titlebar-brand" data-tauri-drag-region>
        <img src={logo} alt="" width={22} height={22} data-tauri-drag-region />
        <span data-tauri-drag-region>{brand.name}</span>
      </div>
      <div className="window-buttons">
        <button type="button" aria-label={t("window.minimize")} title={t("window.minimize")} onClick={() => act("minimize")}>
          <Minus size={16} />
        </button>
        <button type="button" aria-label={t("window.maximize")} title={t("window.maximize")} onClick={() => act("toggleMaximize")}>
          <Square size={13} />
        </button>
        <button type="button" className="close" aria-label={t("common.close")} title={t("common.close")} onClick={() => act("close")}>
          <X size={16} />
        </button>
      </div>
    </header>
  );
}
