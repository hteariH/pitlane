import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, X } from "lucide-react";
import { useTranslation } from "react-i18next";

export function TitleBar() {
  const { t } = useTranslation();
  const win = getCurrentWindow();
  const button = "flex h-9 w-12 items-center justify-center text-muted hover:bg-line hover:text-text";
  return (
    <header data-tauri-drag-region className="flex h-9 shrink-0 items-center border-b border-line bg-panel">
      <span data-tauri-drag-region className="px-4 text-sm font-semibold tracking-wide">
        {t("app.name")}
      </span>
      <div data-tauri-drag-region className="flex-1" />
      <button type="button" aria-label={t("window.minimize")} className={button} onClick={() => void win.minimize()}>
        <Minus size={16} />
      </button>
      <button type="button" aria-label={t("window.maximize")} className={button} onClick={() => void win.toggleMaximize()}>
        <Square size={14} />
      </button>
      <button
        type="button"
        aria-label={t("window.close")}
        className={`${button} hover:bg-accent hover:text-accent-text`}
        onClick={() => void win.close()}
      >
        <X size={16} />
      </button>
    </header>
  );
}
