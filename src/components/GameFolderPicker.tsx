import { open } from "@tauri-apps/plugin-dialog";
import { FolderSearch, FolderOpen } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "../lib/api";
import { useAcRootCheck, useStartScan } from "../lib/library";
import { useSaveSettings, useSettings } from "../lib/settings";

const button =
  "inline-flex items-center gap-2 rounded-md border border-line bg-panel px-3 py-2 text-sm text-text hover:border-accent disabled:opacity-50";

export function GameFolderPicker() {
  const { t } = useTranslation();
  const { data: settings } = useSettings();
  const save = useSaveSettings();
  const startScan = useStartScan();
  const check = useAcRootCheck(settings?.acRoot ?? null);
  const [notFound, setNotFound] = useState(false);
  const [error, setError] = useState<string | null>(null);

  if (!settings) return null;

  const run = (action: () => Promise<void>) => {
    setNotFound(false);
    setError(null);
    action().catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)));
  };

  const choose = async (path: string) => {
    await save.mutateAsync({ ...settings, acRoot: path });
    startScan.mutate();
  };

  const detect = async () => {
    const found = await api.detectAcRoot();
    if (found) await choose(found);
    else setNotFound(true);
  };

  const browse = async () => {
    const picked = await open({ directory: true, multiple: false, defaultPath: settings.acRoot ?? undefined });
    if (typeof picked === "string") await choose(picked);
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="text-sm">
        <span className="font-mono">{settings.acRoot ?? t("gameFolder.notSet")}</span>
        {check.data && (
          <p className={check.data === "ok" ? "mt-1 text-muted" : "mt-1 text-accent"}>
            {t(`gameFolder.check.${check.data}`)}
          </p>
        )}
      </div>
      <div className="flex gap-2">
        <button type="button" className={button} onClick={() => run(detect)}>
          <FolderSearch size={16} aria-hidden />
          {t("gameFolder.detect")}
        </button>
        <button type="button" className={button} onClick={() => run(browse)}>
          <FolderOpen size={16} aria-hidden />
          {t("gameFolder.browse")}
        </button>
      </div>
      {notFound && <p className="text-sm text-accent">{t("gameFolder.notFound")}</p>}
      {error && (
        <p role="alert" className="text-sm text-accent">
          {t("gameFolder.error", { error })}
        </p>
      )}
    </div>
  );
}
