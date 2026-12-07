import { useEffect, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { actionButton } from "../library/details";

interface Props {
  pending: boolean;
  error: string | null;
  onCancel: () => void;
  onAdd: (address: string) => void;
}

export function AddServerDialog({ pending, error, onCancel, onAdd }: Props) {
  const { t } = useTranslation();
  const [address, setAddress] = useState("");

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !pending) onCancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel, pending]);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    const trimmed = address.trim();
    if (!trimmed || pending) return;
    onAdd(trimmed);
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
      onClick={() => {
        if (!pending) onCancel();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="add-server-title"
        onClick={(e) => e.stopPropagation()}
        className="flex w-full max-w-md flex-col gap-4 rounded-xl border border-line bg-panel p-5 shadow-2xl"
      >
        <h2 id="add-server-title" className="text-base font-semibold">
          {t("online.addTitle")}
        </h2>
        <p className="text-sm text-muted">{t("online.addHint")}</p>
        <form onSubmit={submit} className="flex flex-col gap-3">
          <input
            autoFocus
            aria-label={t("online.address")}
            placeholder={t("online.addressPlaceholder")}
            value={address}
            onChange={(e) => setAddress(e.target.value)}
            disabled={pending}
            className="rounded-md border border-line bg-bg px-3 py-2 text-sm text-text outline-none focus:border-accent"
          />
          {error && (
            <p role="alert" className="text-sm text-accent">
              {error}
            </p>
          )}
          <div className="flex justify-end gap-2">
            <button type="button" onClick={onCancel} disabled={pending} className={actionButton}>
              {t("common.cancel")}
            </button>
            <button
              type="submit"
              disabled={!address.trim() || pending}
              className="rounded-md bg-accent px-3 py-1.5 text-sm font-medium text-accent-text hover:opacity-90 disabled:opacity-50"
            >
              {pending ? t("online.adding") : t("online.addConfirm")}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
