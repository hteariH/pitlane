import { getCurrentWebview } from "@tauri-apps/api/webview";
import { error as logError } from "@tauri-apps/plugin-log";
import { FileArchive, FolderOpen, PackageOpen } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { ModStatus } from "../../lib/api";
import { chooseSources, isModBusy, useAnalyzeMods, useDiscardMods, useModStatus } from "../../lib/mods";
import { actionButton } from "../library/details";
import { card } from "../drive/fields";
import { ModPreviewCard } from "./ModPreviewCard";

function Outcome({ status, onDismiss }: { status: ModStatus; onDismiss: () => void }) {
  const { t } = useTranslation();
  if (status.phase === "unpacking" || status.phase === "installing") {
    return (
      <progress
        aria-label={t(`mods.phase.${status.phase}`)}
        value={status.total > 0 ? status.done : undefined}
        max={status.total > 0 ? status.total : undefined}
        className="w-full accent-accent"
      />
    );
  }
  if (status.phase === "done" && status.result) {
    const r = status.result;
    return (
      <div role="status" className="flex flex-col gap-2 text-sm">
        <p>{t("mods.result", { installed: r.installed, replaced: r.replaced, kept: r.kept, skipped: r.skipped })}</p>
        {r.backupDir && <p className="text-xs text-muted">{t("mods.backups", { dir: r.backupDir })}</p>}
        <button type="button" className={`${actionButton} self-start`} onClick={onDismiss}>
          {t("mods.ok")}
        </button>
      </div>
    );
  }
  if (status.phase === "failed" && status.error) {
    return (
      <div className="flex flex-col gap-2 text-sm">
        <p role="alert" className="text-accent">
          {t(`mods.errors.${status.error.code}`, {
            detail: status.error.detail,
            defaultValue: t("mods.errors.other", { detail: status.error.detail }),
          })}
        </p>
        <button type="button" className={`${actionButton} self-start`} onClick={onDismiss}>
          {t("mods.dismiss")}
        </button>
      </div>
    );
  }
  return null;
}

export function InstallPanel() {
  const { t } = useTranslation();
  const { data: status } = useModStatus();
  const analyze = useAnalyzeMods();
  const discard = useDiscardMods();
  const [dragging, setDragging] = useState(false);
  const [choosing, setChoosing] = useState(false);
  const { mutate } = analyze;
  const busy = isModBusy(status) || analyze.isPending;
  // Drops are ignored while unpacking, installing or previewing; a ref keeps the listener subscribed once.
  const ignoreDrops = useRef(false);
  ignoreDrops.current = busy || status?.phase === "ready";

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const drag = event.payload;
        if (drag.type === "enter" || drag.type === "over") setDragging(true);
        else if (drag.type === "leave") setDragging(false);
        else {
          setDragging(false);
          if (drag.paths.length > 0 && !ignoreDrops.current) mutate(drag.paths);
        }
      })
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch((e: unknown) => void logError(`listening for file drops failed: ${String(e)}`));
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [mutate]);

  const choose = (kind: "archive" | "folder") => {
    // One native dialog at a time: rapid clicks must not stack duplicate dialogs.
    if (choosing) return;
    setChoosing(true);
    chooseSources(kind, t("mods.archives"))
      .then((paths) => {
        if (paths) mutate(paths);
      })
      .catch((e: unknown) => void logError(`choosing mod files failed: ${String(e)}`))
      .finally(() => setChoosing(false));
  };

  return (
    <section aria-labelledby="mods-install" className={card}>
      <h2 id="mods-install" className="text-lg font-semibold">
        {t("mods.install")}
      </h2>
      {status?.phase === "ready" && status.preview ? (
        <ModPreviewCard key={status.preview.job} preview={status.preview} onCancel={() => discard.mutate()} />
      ) : (
        <>
          <div
            role="group"
            aria-label={t("mods.dropZone")}
            data-dragging={dragging}
            className={`flex flex-col items-center gap-3 rounded-lg border-2 border-dashed p-8 text-center ${
              dragging ? "border-accent bg-line" : "border-line"
            }`}
          >
            <PackageOpen size={32} aria-hidden className="text-muted" />
            <p className="text-sm">{t("mods.dropHint")}</p>
            <p className="text-xs text-muted">{t("mods.formats")}</p>
            <div className="flex gap-2">
              <button type="button" className={`${actionButton} disabled:opacity-50`} disabled={busy || choosing} onClick={() => choose("archive")}>
                <FileArchive size={16} aria-hidden />
                {t("mods.chooseArchive")}
              </button>
              <button type="button" className={`${actionButton} disabled:opacity-50`} disabled={busy || choosing} onClick={() => choose("folder")}>
                <FolderOpen size={16} aria-hidden />
                {t("mods.chooseFolder")}
              </button>
            </div>
          </div>
          {status && <Outcome status={status} onDismiss={() => discard.mutate()} />}
          {analyze.error && (
            <p role="alert" className="text-sm text-accent">
              {analyze.error.message}
            </p>
          )}
        </>
      )}
    </section>
  );
}
