import { useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderSearch, FolderOpen } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { api, type AcRootCheck } from "../lib/api";
import { CSP_INFO_KEY } from "../lib/csp";
import { useAcRootCheck, useStartScan } from "../lib/library";
import { useSettings, useUpdateSettings } from "../lib/settings";

const button =
  "inline-flex items-center gap-2 rounded-md border border-line bg-panel px-3 py-2 text-sm text-text hover:border-accent disabled:opacity-50";

export function GameFolderPicker() {
  const { t } = useTranslation();
  const { data: settings } = useSettings();
  const queryClient = useQueryClient();
  const updateSettings = useUpdateSettings();
  const startScan = useStartScan();
  const check = useAcRootCheck(settings?.acRoot ?? null);
  const [notFound, setNotFound] = useState(false);
  const [rejected, setRejected] = useState<Exclude<AcRootCheck, "ok"> | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Guards the buttons while a native dialog or a check is in flight (no duplicate dialogs).
  const [busy, setBusy] = useState(false);

  if (!settings) return null;

  const run = (action: () => Promise<void>) => {
    if (busy) return;
    setBusy(true);
    setNotFound(false);
    setRejected(null);
    setError(null);
    action()
      .catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)))
      .finally(() => setBusy(false));
  };

  // Only a folder that passes the backend check is ever saved, so an invalid pick can neither
  // replace a working folder nor unmount the setup screen that explains the problem.
  const choose = async (path: string) => {
    const result = await api.checkAcRoot(path);
    if (result !== "ok") {
      setRejected(result);
      return;
    }
    await updateSettings({ acRoot: path });
    // The backend drops its CSP cache on a folder change; the cached status belongs to the old folder.
    void queryClient.invalidateQueries({ queryKey: CSP_INFO_KEY });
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
        <button type="button" className={button} disabled={busy} onClick={() => run(detect)}>
          <FolderSearch size={16} aria-hidden />
          {t("gameFolder.detect")}
        </button>
        <button type="button" className={button} disabled={busy} onClick={() => run(browse)}>
          <FolderOpen size={16} aria-hidden />
          {t("gameFolder.browse")}
        </button>
      </div>
      {notFound && <p className="text-sm text-accent">{t("gameFolder.notFound")}</p>}
      {rejected && (
        <p role="alert" className="text-sm text-accent">
          {t("gameFolder.rejected", { reason: t(`gameFolder.check.${rejected}`) })}
        </p>
      )}
      {error && (
        <p role="alert" className="text-sm text-accent">
          {t("gameFolder.error", { error })}
        </p>
      )}
    </div>
  );
}
