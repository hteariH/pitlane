import { useTranslation } from "react-i18next";

const button = "inline-flex items-center gap-2 rounded-md border border-line px-3 py-1.5 text-sm hover:border-accent";

interface Props {
  title: string;
  message: string;
  confirmLabel: string;
  onConfirm: () => void;
  onCancel: () => void;
}

/** Modal yes/no question; Cancel is focused, Escape and a click outside cancel. */
export function ConfirmDialog({ title, message, confirmLabel, onConfirm, onCancel }: Props) {
  const { t } = useTranslation();
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
      onClick={onCancel}
      onKeyDown={(e) => {
        if (e.key === "Escape") onCancel();
      }}
    >
      <div
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="confirm-title"
        aria-describedby="confirm-text"
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-md rounded-xl border border-line bg-panel p-5 shadow-2xl"
      >
        <h2 id="confirm-title" className="text-lg font-semibold">
          {title}
        </h2>
        <p id="confirm-text" className="mt-2 text-sm text-muted">
          {message}
        </p>
        <div className="mt-4 flex justify-end gap-2">
          <button type="button" autoFocus className={button} onClick={onCancel}>
            {t("common.cancel")}
          </button>
          <button type="button" className={`${button} border-accent text-accent`} onClick={onConfirm}>
            {confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
