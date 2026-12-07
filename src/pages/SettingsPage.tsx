import { error as logError } from "@tauri-apps/plugin-log";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Download, ExternalLink, FolderOpen, RefreshCw, Upload } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import type { Language, Theme } from "../bindings";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { GameFolderPicker } from "../components/GameFolderPicker";
import { api, type AppDir, type Settings, type UserDataSummary } from "../lib/api";
import {
  chooseExportPath,
  chooseImportPath,
  useAppInfo,
  useCheckForUpdates,
  useExportUserData,
  useImportUserData,
} from "../lib/release";
import { useSaveSettings, useSettings } from "../lib/settings";

const field = "flex flex-col gap-1.5";
const select =
  "w-72 rounded-md border border-line bg-panel px-3 py-2 text-sm text-text outline-none focus:border-accent";
const button =
  "inline-flex items-center gap-2 rounded-md border border-line bg-panel px-3 py-1.5 text-sm text-text hover:border-accent disabled:opacity-50";

function LobbyUrlField({ value, onSave }: { value: string | null; onSave: (next: string | null) => void }) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState(value ?? "");
  const trimmed = draft.trim();
  const dirty = (trimmed || null) !== (value ?? null);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    onSave(trimmed || null);
  };
  return (
    <form onSubmit={submit} className={field}>
      <label htmlFor="settings-lobby-url" className="text-sm text-muted">
        {t("settings.lobbyUrl")}
      </label>
      <div className="flex max-w-lg gap-2">
        <input
          id="settings-lobby-url"
          type="text"
          placeholder={t("settings.lobbyUrlPlaceholder")}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          className="min-w-0 flex-1 rounded-md border border-line bg-panel px-3 py-2 text-sm text-text outline-none focus:border-accent"
        />
        <button
          type="submit"
          disabled={!dirty}
          className="rounded-md border border-line bg-panel px-3 py-2 text-sm text-text hover:border-accent disabled:opacity-50"
        >
          {t("settings.save")}
        </button>
      </div>
      <p className="text-xs text-muted">{t("settings.lobbyUrlHint")}</p>
    </form>
  );
}

export function SettingsPage() {
  const { t } = useTranslation();
  const { data: settings } = useSettings();
  const save = useSaveSettings();
  const appInfo = useAppInfo();
  const exportData = useExportUserData();
  const importData = useImportUserData();
  const checkUpdates = useCheckForUpdates();

  const [pickingBackup, setPickingBackup] = useState(false);
  const [pendingImportPath, setPendingImportPath] = useState<string | null>(null);
  const [backupNotice, setBackupNotice] = useState<{
    kind: "exported" | "imported";
    summary: UserDataSummary;
  } | null>(null);
  const [aboutError, setAboutError] = useState<string | null>(null);

  if (!settings) return null;
  const update = (patch: Partial<Settings>) => save.mutate({ ...settings, ...patch });

  const backupBusy = pickingBackup || exportData.isPending || importData.isPending;
  const backupError = exportData.error ?? importData.error;

  const handleExport = async () => {
    if (backupBusy) return;
    exportData.reset();
    importData.reset();
    setBackupNotice(null);
    setPickingBackup(true);
    try {
      const path = await chooseExportPath(t("settings.backupFilter"));
      if (path) {
        exportData.mutate(path, {
          onSuccess: (summary) => setBackupNotice({ kind: "exported", summary }),
        });
      }
    } catch (e: unknown) {
      void logError(`choosing backup export path failed: ${String(e)}`);
    } finally {
      setPickingBackup(false);
    }
  };

  const handleChooseImport = async () => {
    if (backupBusy) return;
    exportData.reset();
    importData.reset();
    setBackupNotice(null);
    setPickingBackup(true);
    try {
      const path = await chooseImportPath(t("settings.backupFilter"));
      if (path) {
        setPendingImportPath(path);
      }
    } catch (e: unknown) {
      void logError(`choosing backup import file failed: ${String(e)}`);
    } finally {
      setPickingBackup(false);
    }
  };

  const handleOpenFolder = (kind: AppDir) => {
    setAboutError(null);
    void api.openAppDir(kind).catch((e: unknown) => {
      void logError(`opening app folder ${kind} failed: ${String(e)}`);
      setAboutError(t("library.openFolderFailed"));
    });
  };

  const handleOpenRelease = (url: string) => {
    if (!/^https:\/\//i.test(url)) return;
    setAboutError(null);
    void openUrl(url).catch((e: unknown) => {
      void logError(`opening release URL failed: ${String(e)}`);
      setAboutError(String(e));
    });
  };

  return (
    <section className="mx-auto flex max-w-3xl flex-col gap-6 pb-8">
      <h1 className="text-2xl font-semibold">{t("nav.settings")}</h1>

      <div className={field}>
        <label htmlFor="settings-language" className="text-sm text-muted">
          {t("settings.language")}
        </label>
        <select
          id="settings-language"
          className={select}
          value={settings.language ?? "auto"}
          onChange={(e) =>
            update({ language: e.target.value === "auto" ? null : (e.target.value as Language) })
          }
        >
          <option value="auto">{t("settings.languageAuto")}</option>
          <option value="en">English</option>
          <option value="uk">Українська</option>
        </select>
      </div>

      <div className={field}>
        <label htmlFor="settings-theme" className="text-sm text-muted">
          {t("settings.theme")}
        </label>
        <select
          id="settings-theme"
          className={select}
          value={settings.theme}
          onChange={(e) => update({ theme: e.target.value as Theme })}
        >
          <option value="dark">{t("settings.themeDark")}</option>
          <option value="light">{t("settings.themeLight")}</option>
        </select>
      </div>

      <div className="flex flex-col gap-2">
        <h2 className="text-lg font-semibold">{t("gameFolder.title")}</h2>
        <GameFolderPicker />
      </div>

      <div className="flex flex-col gap-2">
        <h2 className="text-lg font-semibold">{t("nav.online")}</h2>
        <LobbyUrlField key={settings.lobbyUrl ?? ""} value={settings.lobbyUrl} onSave={(lobbyUrl) => update({ lobbyUrl })} />
      </div>

      <div className="flex flex-col gap-2 border-t border-line pt-4">
        <h2 className="text-lg font-semibold">{t("settings.backupTitle")}</h2>
        <p className="text-xs text-muted">{t("settings.backupHint")}</p>
        <div className="flex flex-wrap items-center gap-2">
          <button type="button" disabled={backupBusy} className={button} onClick={() => void handleExport()}>
            <Download size={15} aria-hidden />
            {t("settings.backupExport")}
          </button>
          <button type="button" disabled={backupBusy} className={button} onClick={() => void handleChooseImport()}>
            <Upload size={15} aria-hidden />
            {t("settings.backupImport")}
          </button>
        </div>
        {backupNotice && (
          <p role="status" className="text-xs text-muted">
            {t(
              backupNotice.kind === "exported" ? "settings.backupExported" : "settings.backupImported",
              backupNotice.summary,
            )}
          </p>
        )}
        {backupError && (
          <p role="alert" className="text-xs text-accent">
            {backupError.message}
          </p>
        )}
      </div>

      <div className="flex flex-col gap-2 border-t border-line pt-4">
        <h2 className="text-lg font-semibold">{t("settings.aboutTitle")}</h2>
        {appInfo.data && (
          <p className="text-sm text-muted">
            {t("settings.version", { version: appInfo.data.version })}
          </p>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={checkUpdates.isPending}
            className={button}
            onClick={() => {
              setAboutError(null);
              checkUpdates.reset();
              checkUpdates.mutate();
            }}
          >
            <RefreshCw size={15} className={checkUpdates.isPending ? "animate-spin" : ""} aria-hidden />
            {checkUpdates.isPending ? t("settings.updatesChecking") : t("settings.updatesCheck")}
          </button>
          {appInfo.data && (
            <>
              <button
                type="button"
                className={button}
                onClick={() => handleOpenFolder("logs")}
              >
                <FolderOpen size={15} aria-hidden />
                {t("settings.openLogs")}
              </button>
              <button
                type="button"
                className={button}
                onClick={() => handleOpenFolder("backups")}
              >
                <FolderOpen size={15} aria-hidden />
                {t("settings.openBackups")}
              </button>
            </>
          )}
        </div>

        {!checkUpdates.isPending && checkUpdates.data && (() => {
          const updateInfo = checkUpdates.data;
          return (
            <div role="status" className="flex flex-wrap items-center gap-2 text-xs text-muted">
              {updateInfo.status === "upToDate" && (
                <span>{t("settings.updatesUpToDate", { version: updateInfo.currentVersion })}</span>
              )}
              {updateInfo.status === "notConfigured" && (
                <span>{t("settings.updatesNotConfigured")}</span>
              )}
              {updateInfo.status === "updateAvailable" && (
                <>
                  <span className="text-text">
                    {t("settings.updatesAvailable", { version: updateInfo.latestVersion })}
                  </span>
                  <button
                    type="button"
                    onClick={() => handleOpenRelease(updateInfo.releaseUrl)}
                    className="inline-flex items-center gap-1 text-accent hover:underline"
                  >
                    {t("settings.updatesOpenRelease")}
                    <ExternalLink size={12} aria-hidden />
                  </button>
                </>
              )}
            </div>
          );
        })()}
        {(checkUpdates.error || aboutError) && (
          <p role="alert" className="text-xs text-accent">
            {checkUpdates.error?.message ?? aboutError}
          </p>
        )}
      </div>

      {pendingImportPath && (
        <ConfirmDialog
          title={t("settings.backupImportTitle")}
          message={t("settings.backupImportText")}
          confirmLabel={t("settings.backupImportConfirm")}
          onCancel={() => setPendingImportPath(null)}
          onConfirm={() => {
            const path = pendingImportPath;
            setPendingImportPath(null);
            importData.mutate(path, {
              onSuccess: (summary) => setBackupNotice({ kind: "imported", summary }),
            });
          }}
        />
      )}
    </section>
  );
}
