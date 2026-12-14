import { Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import type { ContentKind, LibraryQuery } from "../../lib/api";
import { EMPTY_QUERY, useCars, useTracks } from "../../lib/library";
import { isModBusy, useContentLock, useDeleteContent, useDisabledContent, useModStatus, useSetContentEnabled } from "../../lib/mods";
import { actionButton } from "../library/details";
import { card } from "../drive/fields";

interface Entry {
  kind: ContentKind;
  id: string;
  name: string;
  enabled: boolean;
}

const MOD_QUERY: LibraryQuery = { ...EMPTY_QUERY, origin: "mod" };

export function InstalledList() {
  const { t } = useTranslation();
  const cars = useCars(MOD_QUERY);
  const tracks = useTracks(MOD_QUERY);
  const disabled = useDisabledContent();
  const setEnabled = useSetContentEnabled();
  const remove = useDeleteContent();
  const modStatus = useModStatus();
  const lock = useContentLock();
  const busy = setEnabled.isPending || remove.isPending || isModBusy(modStatus.data) || lock !== null;
  const [confirm, setConfirm] = useState<Entry | null>(null);

  const trackIds = new Set<string>();
  const entries: Entry[] = [
    ...(cars.data ?? []).map((c): Entry => ({ kind: "car", id: c.id, name: c.name, enabled: true })),
    // One row per track folder, named after its first layout.
    ...(tracks.data ?? [])
      .filter((tr) => !trackIds.has(tr.id) && Boolean(trackIds.add(tr.id)))
      .map((tr): Entry => ({ kind: "track", id: tr.id, name: tr.name, enabled: true })),
    ...(disabled.data ?? []).map((d): Entry => ({ kind: d.kind, id: d.id, name: d.name, enabled: false })),
  ].sort((a, b) => a.name.localeCompare(b.name));
  const error = setEnabled.error ?? remove.error;

  return (
    <section aria-labelledby="mods-installed" className={card}>
      <h2 id="mods-installed" className="text-lg font-semibold">
        {t("mods.installed")}
      </h2>
      {lock && (
        <p role="status" className="text-sm text-muted">
          {t(`mods.locked.${lock}`)}
        </p>
      )}
      {error && (
        <p role="alert" className="text-sm text-accent">
          {error.message}
        </p>
      )}
      {entries.length === 0 ? (
        <p className="text-sm text-muted">{t("mods.noneInstalled")}</p>
      ) : (
        <ul aria-label={t("mods.installed")} className="flex flex-col divide-y divide-line">
          {entries.map((entry) => (
            <li key={`${entry.kind}:${entry.id}:${entry.enabled ? "on" : "off"}`} className="flex items-center gap-3 py-2">
              <input
                type="checkbox"
                role="switch"
                aria-label={t("mods.enabledFor", { name: entry.name })}
                checked={entry.enabled}
                disabled={busy}
                onChange={() => {
                  remove.reset();
                  setEnabled.mutate({ kind: entry.kind, id: entry.id, enabled: !entry.enabled });
                }}
                className="accent-accent"
              />
              <div className="min-w-0 flex-1">
                <div className={`truncate text-sm ${entry.enabled ? "" : "text-muted"}`}>{entry.name}</div>
                <div className="text-xs text-muted">
                  {[t(`mods.kind.${entry.kind}`), entry.id, entry.enabled ? null : t("mods.disabled")].filter(Boolean).join(" · ")}
                </div>
              </div>
              <button
                type="button"
                aria-label={t("mods.uninstallNamed", { name: entry.name })}
                disabled={busy}
                className={actionButton}
                onClick={() => setConfirm(entry)}
              >
                <Trash2 size={16} aria-hidden />
                {t("mods.uninstall")}
              </button>
            </li>
          ))}
        </ul>
      )}
      {confirm && (
        <ConfirmDialog
          title={t("mods.uninstallTitle", { name: confirm.name })}
          message={t("mods.uninstallText", { name: confirm.name })}
          confirmLabel={t("mods.uninstall")}
          onCancel={() => setConfirm(null)}
          onConfirm={() => {
            setEnabled.reset();
            remove.mutate({ kind: confirm.kind, id: confirm.id, disabled: !confirm.enabled });
            setConfirm(null);
          }}
        />
      )}
    </section>
  );
}
