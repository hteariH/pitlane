import { RotateCcw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useApplyDriveSetup, useRecentSetups } from "../../lib/drive";
import { formatLapTime } from "../../lib/format";
import { actionButton } from "../library/details";
import { card } from "./fields";

export function RecentSetups() {
  const { t } = useTranslation();
  const { data: recent } = useRecentSetups();
  const apply = useApplyDriveSetup();

  if (!recent) return null;

  return (
    <section aria-labelledby="drive-recent" className={card}>
      <h2 id="drive-recent" className="text-sm font-semibold text-muted">
        {t("drive.recent")}
      </h2>
      {recent.length === 0 ? (
        <p className="text-sm text-muted">{t("drive.noRecent")}</p>
      ) : (
        <ul className="flex flex-col gap-2">
          {recent.map((r) => (
            <li key={`${r.lastUsed}-${r.carName}-${r.trackName}`} className="flex items-center justify-between gap-3">
              <div className="min-w-0">
                <p className="truncate text-sm">
                  {r.carName} · {r.trackName}
                </p>
                <p className="text-xs text-muted">
                  {t(`drive.modes.${r.setup.mode}`)}
                  {r.bestLapMs != null && <span className="ml-2 tabular-nums">{formatLapTime(r.bestLapMs)}</span>}
                </p>
              </div>
              <button
                type="button"
                className={actionButton}
                aria-label={t("drive.restoreNamed", { car: r.carName, track: r.trackName })}
                onClick={() => void apply(() => r.setup)}
              >
                <RotateCcw size={14} aria-hidden />
                {t("drive.restore")}
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
