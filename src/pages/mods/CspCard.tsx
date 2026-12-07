import { error as logError } from "@tauri-apps/plugin-log";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Download, ExternalLink, FolderArchive, RefreshCw, RotateCcw, X } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import type { CspBackup, CspRelease } from "../../lib/api";
import {
  chooseCspArchive,
  CSP_DOWNLOAD_URL,
  formatMegabytes,
  isCspJobBusy,
  useCancelCspDownload,
  useClearCspJobStatus,
  useCspInfo,
  useCspJobStatus,
  useCspReleases,
  useDownloadCsp,
  useInstallCsp,
  useRollbackCsp,
  useSetCspEnabled,
} from "../../lib/csp";
import { isBusy as isGameBusy, useGameStatus } from "../../lib/drive";
import { isModBusy, useModStatus } from "../../lib/mods";
import { card } from "../drive/fields";
import { actionButton } from "../library/details";

function formatCspVersion(
  t: ReturnType<typeof useTranslation>["t"],
  version: string | null,
  build: number | null,
): string | null {
  if (version && build !== null) return t("mods.csp.versionBuild", { version, build });
  if (version) return t("mods.csp.versionOnly", { version });
  if (build !== null) return t("mods.csp.buildOnly", { build });
  return null;
}

function formatBackupLabel(t: ReturnType<typeof useTranslation>["t"], backup: CspBackup): string {
  const versionText = formatCspVersion(t, backup.version, backup.build);
  if (versionText) return versionText;
  if (!backup.hadDwrite && !backup.hadExtension) return t("mods.csp.stockSnapshot");
  return t("mods.csp.unknownVersion");
}

function formatTimestamp(seconds: number): string {
  if (seconds <= 0) return "";
  return new Date(seconds * 1000).toLocaleString();
}

function localizeTag(t: ReturnType<typeof useTranslation>["t"], rawTag: string): string {
  const key = rawTag.trim().toLowerCase();
  if (key === "recommended") return t("mods.csp.tagRecommended");
  if (key === "tested") return t("mods.csp.tagTested");
  if (key === "untested") return t("mods.csp.tagUntested");
  if (key === "buggy") return t("mods.csp.tagBuggy");
  if (key === "not recommended") return t("mods.csp.tagNotRecommended");
  if (key === "relatively functional") return t("mods.csp.tagRelativelyFunctional");
  return rawTag;
}

function formatSizeMb(t: ReturnType<typeof useTranslation>["t"], sizeMb: string | null): string | null {
  if (!sizeMb) return null;
  const num = sizeMb.trim().split(/\s+/)[0];
  return num ? t("mods.csp.sizeMb", { size: num }) : sizeMb;
}

function formatReleaseOption(
  t: ReturnType<typeof useTranslation>["t"],
  release: CspRelease,
  installedVersion: string | null,
): string {
  const badges: string[] = [];
  if (release.recommended) badges.push(t("mods.csp.tagRecommended"));
  if (release.latest) badges.push(t("mods.csp.tagLatest"));
  if (
    release.tag &&
    !release.tag.toLowerCase().includes("recommended") &&
    !release.tag.toLowerCase().includes("latest")
  ) {
    badges.push(localizeTag(t, release.tag));
  }
  if (installedVersion && release.version === installedVersion) {
    badges.push(t("mods.csp.tagInstalled"));
  }
  return [
    `v${release.version}`,
    badges.length > 0 ? badges.join(", ") : null,
    formatSizeMb(t, release.sizeMb),
  ]
    .filter(Boolean)
    .join(" · ");
}

export function CspCard() {
  const { t } = useTranslation();
  const csp = useCspInfo();
  const releases = useCspReleases();
  const job = useCspJobStatus();
  const download = useDownloadCsp();
  const cancelDownload = useCancelCspDownload();
  const clearJob = useClearCspJobStatus();
  const install = useInstallCsp();
  const setEnabled = useSetCspEnabled();
  const rollback = useRollbackCsp();
  const game = useGameStatus();
  const modStatus = useModStatus();
  const [confirmRollback, setConfirmRollback] = useState<CspBackup | null>(null);
  const [picking, setPicking] = useState(false);
  const [chosenVersion, setChosenVersion] = useState<string>("");

  const info = csp.data;
  const releaseList = releases.data ?? [];
  const defaultVersion =
    releaseList.find((r) => r.recommended)?.version ?? releaseList[0]?.version ?? "";
  const selectedVersion =
    chosenVersion && releaseList.some((r) => r.version === chosenVersion)
      ? chosenVersion
      : defaultVersion;

  const jobBusy = isCspJobBusy(job.data);
  const busy =
    picking ||
    jobBusy ||
    download.isPending ||
    install.isPending ||
    setEnabled.isPending ||
    rollback.isPending ||
    isGameBusy(game.data) ||
    isModBusy(modStatus.data);

  const error =
    download.error ?? install.error ?? setEnabled.error ?? rollback.error ?? csp.error;

  const resetMutations = () => {
    download.reset();
    install.reset();
    setEnabled.reset();
    rollback.reset();
  };

  const handleInstallZip = async () => {
    if (busy) return;
    resetMutations();
    setPicking(true);
    try {
      const archivePath = await chooseCspArchive(t("mods.csp.zipFilter"));
      if (archivePath) {
        install.mutate(archivePath);
      }
    } catch (e: unknown) {
      void logError(`choosing CSP archive failed: ${String(e)}`);
    } finally {
      setPicking(false);
    }
  };

  const handleDownloadInstall = () => {
    if (busy || !selectedVersion) return;
    resetMutations();
    download.mutate(selectedVersion);
  };

  const handleGetCsp = () => {
    void openUrl(CSP_DOWNLOAD_URL).catch((e: unknown) =>
      void logError(`opening CSP download page failed: ${String(e)}`),
    );
  };

  const versionLabel = info ? formatCspVersion(t, info.version, info.build) : null;
  const statusText = !info
    ? null
    : !info.installed
      ? t("mods.csp.notInstalled")
      : info.enabled
        ? [t("mods.csp.enabled"), versionLabel ?? t("mods.csp.unknownVersion")].join(" · ")
        : [
            t("mods.csp.disabled"),
            versionLabel,
            info.disabledExternally ? t("mods.csp.disabledExternally") : null,
          ]
            .filter(Boolean)
            .join(" · ");

  return (
    <section aria-labelledby="mods-csp" className={card}>
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex items-center gap-3">
          {info?.installed && (
            <input
              type="checkbox"
              role="switch"
              aria-label={t("mods.csp.toggleLabel")}
              checked={info.enabled}
              disabled={busy}
              onChange={() => {
                resetMutations();
                setEnabled.mutate(!info.enabled);
              }}
              className="accent-accent"
            />
          )}
          <div>
            <h2 id="mods-csp" className="text-lg font-semibold">
              {t("mods.csp.title")}
            </h2>
            {statusText && (
              <p className={`text-sm ${info?.enabled ? "text-text" : "text-muted"}`}>
                {statusText}
              </p>
            )}
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={busy}
            className={`${actionButton} disabled:opacity-50`}
            onClick={() => void handleInstallZip()}
          >
            <FolderArchive size={16} aria-hidden />
            {install.isPending ? t("mods.csp.installing") : t("mods.csp.installFromZip")}
          </button>
          <button type="button" className={actionButton} onClick={handleGetCsp}>
            <ExternalLink size={16} aria-hidden />
            {t("mods.csp.getCsp")}
          </button>
        </div>
      </div>

      {/* Automatic download & install from public acstuff.club/patch catalog */}
      <div className="flex flex-col gap-2 rounded-lg border border-line bg-bg/60 p-3">
        <div className="flex flex-wrap items-center gap-2">
          <select
            aria-label={t("mods.csp.chooseVersion")}
            disabled={busy || releaseList.length === 0}
            value={selectedVersion}
            onChange={(e) => setChosenVersion(e.target.value)}
            className="min-w-0 flex-1 rounded-md border border-line bg-panel px-2.5 py-1.5 text-sm text-text outline-none focus:border-accent disabled:opacity-50"
          >
            {releaseList.length === 0 ? (
              <option value="">
                {releases.isLoading ? t("mods.csp.loadingVersions") : t("mods.csp.noVersions")}
              </option>
            ) : (
              releaseList.map((rel) => (
                <option key={rel.version} value={rel.version}>
                  {formatReleaseOption(t, rel, info?.version ?? null)}
                </option>
              ))
            )}
          </select>
          <button
            type="button"
            disabled={busy || !selectedVersion}
            onClick={handleDownloadInstall}
            className="inline-flex items-center gap-1.5 rounded-md bg-accent px-3 py-1.5 text-sm font-medium text-accent-text hover:opacity-90 disabled:opacity-50"
          >
            <Download size={15} aria-hidden />
            {t("mods.csp.downloadInstall")}
          </button>
          <button
            type="button"
            aria-label={t("mods.csp.refreshVersions")}
            disabled={releases.isFetching}
            onClick={() => void releases.refetch()}
            className={`${actionButton} disabled:opacity-50`}
          >
            <RefreshCw size={15} className={releases.isFetching ? "animate-spin" : ""} aria-hidden />
          </button>
        </div>

        {releases.error && (
          <p className="text-xs text-muted">
            {t("mods.csp.catalogError", { detail: releases.error.message })}
          </p>
        )}

        {job.data?.phase === "downloading" && (
          <div className="flex flex-col gap-1.5 pt-1">
            <div className="flex items-center justify-between gap-2 text-xs text-muted">
              <span>
                {job.data.totalKb > 0
                  ? t("mods.csp.downloadingProgress", {
                      version: job.data.version ?? "",
                      done: formatMegabytes(job.data.downloadedKb),
                      total: formatMegabytes(job.data.totalKb),
                    })
                  : t("mods.csp.downloadingUnknown", {
                      version: job.data.version ?? "",
                      done: formatMegabytes(job.data.downloadedKb),
                    })}
              </span>
              <button
                type="button"
                disabled={cancelDownload.isPending}
                onClick={() => cancelDownload.mutate()}
                className="inline-flex items-center gap-1 text-muted hover:text-text disabled:opacity-50"
              >
                <X size={13} aria-hidden />
                {t("common.cancel")}
              </button>
            </div>
            <progress
              aria-label={t("mods.csp.downloadingLabel")}
              max={job.data.totalKb > 0 ? job.data.totalKb : undefined}
              value={job.data.totalKb > 0 ? Math.min(job.data.downloadedKb, job.data.totalKb) : undefined}
              className="h-2 w-full overflow-hidden rounded-full accent-accent"
            />
          </div>
        )}

        {job.data?.phase === "installing" && (
          <div className="flex flex-col gap-1.5 pt-1">
            <span className="text-xs text-muted">
              {t("mods.csp.installingVersion", { version: job.data.version ?? "" })}
            </span>
            <progress
              aria-label={t("mods.csp.installing")}
              className="h-2 w-full overflow-hidden rounded-full accent-accent"
            />
          </div>
        )}

        {job.data?.phase === "done" && (
          <div role="status" className="flex items-center justify-between gap-2 pt-1 text-xs text-text">
            <span>{t("mods.csp.installedVersion", { version: job.data.version ?? "" })}</span>
            <button
              type="button"
              onClick={() => clearJob.mutate()}
              className="shrink-0 text-muted hover:text-text"
            >
              {t("mods.dismiss")}
            </button>
          </div>
        )}

        {!error && job.data?.phase === "failed" && job.data.error && (
          <div role="alert" className="flex items-center justify-between gap-2 pt-1 text-xs text-accent">
            <span>{job.data.error}</span>
            <button
              type="button"
              onClick={() => clearJob.mutate()}
              className="shrink-0 text-muted hover:text-text"
            >
              {t("mods.dismiss")}
            </button>
          </div>
        )}
      </div>

      <p className="text-xs text-muted">{t("mods.csp.hint")}</p>

      {error && (
        <p role="alert" className="text-sm text-accent">
          {error.message}
        </p>
      )}

      {info && info.backups.length > 0 && (
        <div className="flex flex-col gap-2 border-t border-line pt-3">
          <h3 className="text-sm font-medium text-muted">{t("mods.csp.backupsTitle")}</h3>
          <ul aria-label={t("mods.csp.backupsTitle")} className="flex flex-col divide-y divide-line">
            {info.backups.map((backup) => {
              const label = formatBackupLabel(t, backup);
              const date = formatTimestamp(backup.createdAt);
              return (
                <li key={backup.id} className="flex items-center justify-between gap-3 py-2">
                  <div className="min-w-0">
                    <div className="truncate text-sm text-text">{label}</div>
                    <div className="text-xs text-muted">
                      {[date, backup.id].filter(Boolean).join(" · ")}
                    </div>
                  </div>
                  <button
                    type="button"
                    aria-label={t("mods.csp.rollbackNamed", { label: `${label} (${backup.id})` })}
                    disabled={busy}
                    className={`${actionButton} disabled:opacity-50`}
                    onClick={() => setConfirmRollback(backup)}
                  >
                    <RotateCcw size={15} aria-hidden />
                    {t("mods.csp.rollback")}
                  </button>
                </li>
              );
            })}
          </ul>
        </div>
      )}

      {confirmRollback && (
        <ConfirmDialog
          title={t("mods.csp.rollbackTitle")}
          message={t("mods.csp.rollbackText", { label: formatBackupLabel(t, confirmRollback) })}
          confirmLabel={t("mods.csp.rollback")}
          onCancel={() => setConfirmRollback(null)}
          onConfirm={() => {
            resetMutations();
            rollback.mutate(confirmRollback.id);
            setConfirmRollback(null);
          }}
        />
      )}
    </section>
  );
}
