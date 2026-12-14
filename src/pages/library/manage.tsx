import { EyeOff, Plus, Trash2, X } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import type { ContentKind, Origin } from "../../lib/api";
import { useSetUserTag, useUserTags } from "../../lib/library";
import { isModBusy, useContentLock, useDeleteContent, useModStatus, useSetContentEnabled } from "../../lib/mods";
import { actionButton } from "./details";

interface ManageProps {
  kind: ContentKind;
  /** Folder id (for tracks: the track folder, all layouts). */
  id: string;
  name: string;
  origin: Origin;
  /** Called after the item left the library, so the page can drop the selection. */
  onRemoved: () => void;
}

/** Disable / Delete for mod content; Kunos content gets no buttons. */
export function ManageActions({ kind, id, name, origin, onRemoved }: ManageProps) {
  const { t } = useTranslation();
  const disable = useSetContentEnabled();
  const remove = useDeleteContent();
  const modStatus = useModStatus();
  const lock = useContentLock();
  const [confirm, setConfirm] = useState(false);
  if (origin === "kunos") return null;
  const busy = disable.isPending || remove.isPending || isModBusy(modStatus.data) || lock !== null;
  const error = disable.error ?? remove.error;
  return (
    <>
      <div className="flex gap-2">
        <button
          type="button"
          className={`${actionButton} disabled:opacity-50`}
          disabled={busy}
          onClick={() => {
            remove.reset();
            disable.mutate({ kind, id, enabled: false }, { onSuccess: onRemoved });
          }}
        >
          <EyeOff size={16} aria-hidden />
          {t("library.disable")}
        </button>
        <button type="button" className={`${actionButton} disabled:opacity-50`} disabled={busy} onClick={() => setConfirm(true)}>
          <Trash2 size={16} aria-hidden />
          {t("library.delete")}
        </button>
      </div>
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
      {confirm && (
        <ConfirmDialog
          title={t("library.deleteTitle", { name })}
          message={t("library.deleteText", { name })}
          confirmLabel={t("library.delete")}
          onCancel={() => setConfirm(false)}
          onConfirm={() => {
            setConfirm(false);
            disable.reset();
            remove.mutate({ kind, id, disabled: false }, { onSuccess: onRemoved });
          }}
        />
      )}
    </>
  );
}

/** The user's own tags; `id` is the car id or the track key. */
export function UserTags({ kind, id }: { kind: ContentKind; id: string }) {
  const { t } = useTranslation();
  const { data: tags } = useUserTags(kind, id);
  const setTag = useSetUserTag();
  const [draft, setDraft] = useState("");
  const add = (e: FormEvent) => {
    e.preventDefault();
    const tag = draft.trim();
    if (!tag) return;
    setTag.mutate({ kind, id, tag, on: true }, { onSuccess: () => setDraft("") });
  };
  return (
    <div>
      <h3 className="mb-2 text-sm font-semibold">{t("library.myTags")}</h3>
      {(tags ?? []).length > 0 && (
        <ul aria-label={t("library.myTags")} className="mb-2 flex flex-wrap gap-1">
          {(tags ?? []).map((tag) => (
            <li key={tag} className="inline-flex items-center gap-1 rounded bg-line px-2 py-0.5 text-xs">
              {tag}
              <button
                type="button"
                aria-label={t("library.removeTag", { tag })}
                disabled={setTag.isPending}
                className="text-muted hover:text-accent disabled:opacity-50"
                onClick={() => setTag.mutate({ kind, id, tag, on: false })}
              >
                <X size={12} aria-hidden />
              </button>
            </li>
          ))}
        </ul>
      )}
      <form onSubmit={add} className="flex gap-2">
        <input
          aria-label={t("library.newTag")}
          placeholder={t("library.newTag")}
          maxLength={40}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          className="min-w-0 flex-1 rounded-md border border-line bg-bg px-2 py-1.5 text-sm text-text outline-none focus:border-accent"
        />
        <button type="submit" className={`${actionButton} disabled:opacity-50`} disabled={!draft.trim() || setTag.isPending}>
          <Plus size={16} aria-hidden />
          {t("library.addTag")}
        </button>
      </form>
      {setTag.error && (
        <p role="alert" className="mt-1 text-sm text-accent">
          {setTag.error.message}
        </p>
      )}
    </div>
  );
}
