import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { AlertTriangle, FolderOpen, Star } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

export const actionButton =
  "inline-flex items-center gap-2 rounded-md border border-line px-3 py-1.5 text-sm hover:border-accent";

export function Fact({ label, value }: { label: string; value?: string | number | null }) {
  if (value == null || value === "") return null;
  return (
    <div className="flex justify-between gap-4 text-sm">
      <dt className="text-muted">{label}</dt>
      <dd>{value}</dd>
    </div>
  );
}

interface HeaderProps {
  preview: string | null;
  title: string;
  subtitle: string;
  hasProblem: boolean;
  favourite: boolean;
  onToggleFavourite: () => void;
  dir: string;
}

export function DetailsHeader({ preview, title, subtitle, hasProblem, favourite, onToggleFavourite, dir }: HeaderProps) {
  const { t } = useTranslation();
  // Remember which folder failed so the message disappears when another item is selected.
  const [failedDir, setFailedDir] = useState<string | null>(null);
  const openFolder = () => {
    setFailedDir(null);
    revealItemInDir(dir).catch(() => setFailedDir(dir));
  };
  return (
    <>
      {preview && <img src={preview} alt="" className="w-full rounded-lg" />}
      <div>
        <h2 className="text-xl font-semibold">{title}</h2>
        <p className="text-sm text-muted">{subtitle}</p>
      </div>
      {hasProblem && (
        <p className="flex items-center gap-2 text-sm text-accent">
          <AlertTriangle size={16} aria-hidden />
          {t("library.problem")}
        </p>
      )}
      <div className="flex gap-2">
        <button type="button" className={actionButton} onClick={onToggleFavourite}>
          <Star size={16} aria-hidden className={favourite ? "fill-accent text-accent" : ""} />
          {favourite ? t("library.removeFavourite") : t("library.addFavourite")}
        </button>
        <button type="button" className={actionButton} onClick={openFolder}>
          <FolderOpen size={16} aria-hidden />
          {t("library.openFolder")}
        </button>
      </div>
      {failedDir === dir && (
        <p role="alert" className="text-sm text-accent">
          {t("library.openFolderFailed")}
        </p>
      )}
    </>
  );
}
