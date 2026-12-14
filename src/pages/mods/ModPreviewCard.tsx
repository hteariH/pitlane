import { ShieldAlert } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { ItemInfo, ModAction, ModKind, ModPreview, PreviewItem } from "../../lib/api";
import { EMPTY_QUERY, useCars } from "../../lib/library";
import { useContentLock, useInstallMods } from "../../lib/mods";
import { actionButton } from "../library/details";

const KINDS: ModKind[] = ["car", "track", "skin", "weather"];
const control = "rounded-md border border-line bg-bg px-2 py-1.5 text-sm text-text outline-none focus:border-accent";

interface Row {
  action: ModAction;
  skinCar: string | null;
}

const installs = (action: ModAction) => action === "install" || action === "replace";

function details(info: ItemInfo, language: string): string {
  // f64 is exported as `number | null` (NaN serializes to null).
  const modified = info.modifiedMs ?? 0;
  return [
    info.version ? `v${info.version}` : null,
    info.author,
    modified > 0 ? new Date(modified).toLocaleDateString(language) : null,
  ]
    .filter(Boolean)
    .join(" · ");
}

export function ModPreviewCard({ preview, onCancel }: { preview: ModPreview; onCancel: () => void }) {
  const { t, i18n } = useTranslation();
  const install = useInstallMods();
  const lock = useContentLock();
  const { data: cars } = useCars(EMPTY_QUERY);
  const [rows, setRows] = useState<Record<number, Row>>(() =>
    Object.fromEntries(preview.items.map((i) => [i.index, { action: i.defaultAction, skinCar: i.skinCar ?? null }])),
  );
  const set = (index: number, patch: Partial<Row>) => setRows((r) => ({ ...r, [index]: { ...r[index], ...patch } }));

  const carOptions = new Map<string, string>();
  for (const item of preview.items) if (item.kind === "car") carOptions.set(item.id, item.incoming.name);
  for (const car of cars ?? []) if (!carOptions.has(car.id)) carOptions.set(car.id, car.name);
  // A preset skin car that is neither incoming nor installed stays selectable.
  for (const item of preview.items) if (item.skinCar && !carOptions.has(item.skinCar)) carOptions.set(item.skinCar, item.skinCar);
  const sortedCars = [...carOptions].sort((a, b) => a[1].localeCompare(b[1]));

  const missingCar = preview.items.some((i) => i.kind === "skin" && installs(rows[i.index].action) && !rows[i.index].skinCar);
  const anything = preview.items.some((i) => installs(rows[i.index].action));

  const submit = () =>
    install.mutate({
      job: preview.job,
      choices: preview.items.map((i) => ({
        index: i.index,
        action: rows[i.index].action,
        skinCar: i.kind === "skin" ? rows[i.index].skinCar : null,
      })),
    });

  const renderItem = (item: PreviewItem) => {
    const row = rows[item.index];
    const name = item.incoming.name;
    const actions: ModAction[] = item.existing ? ["replace", "keep", "skip"] : ["install", "skip"];
    return (
      <li key={item.index} className="flex flex-col gap-2 rounded-lg border border-line p-3">
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0">
            <div className="font-medium">{name}</div>
            <div className="truncate text-xs text-muted">
              {[item.id, details(item.incoming, i18n.language)].filter(Boolean).join(" · ")}
            </div>
            <div className="truncate text-xs text-muted">{item.path}</div>
          </div>
          <select
            aria-label={t("mods.actionFor", { name })}
            className={control}
            value={row.action}
            onChange={(e) => set(item.index, { action: e.target.value as ModAction })}
          >
            {actions.map((a) => (
              <option key={a} value={a}>
                {t(`mods.actions.${a}`)}
              </option>
            ))}
          </select>
        </div>
        {item.existing && (
          <p className="text-xs text-accent">
            {t("mods.existing", {
              details: [item.existing.name, details(item.existing, i18n.language)].filter(Boolean).join(" · "),
            })}
          </p>
        )}
        {item.kind === "skin" && (
          <select
            aria-label={t("mods.carFor", { name })}
            className={control}
            value={row.skinCar ?? ""}
            onChange={(e) => set(item.index, { skinCar: e.target.value || null })}
          >
            <option value="">{t("mods.chooseCar")}</option>
            {sortedCars.map(([id, carName]) => (
              <option key={id} value={id}>
                {carName}
              </option>
            ))}
          </select>
        )}
      </li>
    );
  };

  return (
    <div className="flex flex-col gap-4">
      {preview.items.length === 0 && <p className="text-sm text-muted">{t("mods.nothingFound")}</p>}
      {KINDS.map((kind) => {
        const items = preview.items.filter((i) => i.kind === kind);
        if (items.length === 0) return null;
        return (
          <section key={kind} aria-labelledby={`preview-${kind}`} className="flex flex-col gap-2">
            <h3 id={`preview-${kind}`} className="text-sm font-semibold">
              {t(`mods.kinds.${kind}`)}
            </h3>
            <ul className="flex flex-col gap-2">{items.map(renderItem)}</ul>
          </section>
        );
      })}
      {preview.executables.length > 0 && (
        <section aria-labelledby="preview-exe" className="rounded-lg border border-accent p-3 text-sm">
          <h3 id="preview-exe" className="flex items-center gap-2 font-medium text-accent">
            <ShieldAlert size={16} aria-hidden />
            {t("mods.executablesTitle")}
          </h3>
          <p className="mt-1 text-xs text-muted">{t("mods.executables")}</p>
          <ul className="mt-1 list-disc pl-5 text-xs">
            {preview.executables.map((path) => (
              <li key={path}>{path}</li>
            ))}
          </ul>
        </section>
      )}
      {preview.unknown.length > 0 && (
        <details className="text-sm">
          <summary className="cursor-pointer text-muted">{t("mods.unknown", { n: preview.unknown.length })}</summary>
          <ul className="mt-1 list-disc pl-5 text-xs text-muted">
            {preview.unknown.map((path) => (
              <li key={path}>{path}</li>
            ))}
          </ul>
        </details>
      )}
      {missingCar && <p className="text-xs text-accent">{t("mods.chooseCarHint")}</p>}
      {lock && (
        <p role="status" className="text-sm text-muted">
          {t(`mods.locked.${lock}`)}
        </p>
      )}
      {install.error && (
        <p role="alert" className="text-sm text-accent">
          {install.error.message}
        </p>
      )}
      <div className="flex gap-2">
        <button
          type="button"
          className={`${actionButton} border-accent disabled:opacity-50`}
          disabled={!anything || missingCar || install.isPending || lock !== null}
          onClick={submit}
        >
          {t("mods.installButton")}
        </button>
        <button type="button" className={actionButton} onClick={onCancel}>
          {t("common.cancel")}
        </button>
      </div>
    </div>
  );
}
