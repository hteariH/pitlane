import { useTranslation } from "react-i18next";
import type { DriveSetup } from "../../lib/api";
import { useTrack } from "../../lib/library";
import { thumbUrl } from "../../lib/thumb";
import { actionButton } from "../library/details";
import { card } from "./fields";

export function TrackCard({ setup, onOpenPicker }: { setup: DriveSetup; onOpenPicker: () => void }) {
  const { t } = useTranslation();
  const { data: track } = useTrack(setup.trackId ?? null, setup.layout);
  const preview = thumbUrl(track?.summary.thumb ?? null);
  const outline = thumbUrl(track?.summary.outline ?? null);
  const info = [track?.summary.country, track?.length, track?.pitboxes ? t("drive.pitboxes", { n: track.pitboxes }) : null]
    .filter(Boolean)
    .join(" · ");

  return (
    <section aria-labelledby="drive-track" className={card}>
      <h2 id="drive-track" className="text-sm font-semibold text-muted">
        {t("drive.track")}
      </h2>
      {!setup.trackId ? (
        <button type="button" onClick={onOpenPicker} className="flex h-40 items-center justify-center rounded-lg border border-dashed border-line text-lg hover:border-accent">
          {t("drive.chooseTrack")}
        </button>
      ) : (
        <div className="flex gap-4">
          <div className="relative h-32 w-56 shrink-0 overflow-hidden rounded-lg bg-line">
            {preview && <img src={preview} alt="" className="h-full w-full object-cover" />}
            {outline && <img src={outline} alt="" className="absolute inset-0 h-full w-full object-contain p-2 opacity-90" />}
          </div>
          <div className="flex min-w-0 flex-1 flex-col justify-between gap-2">
            <div>
              <p className="truncate text-lg font-semibold">{track?.summary.name ?? setup.trackId}</p>
              {info && <p className="text-sm text-muted">{info}</p>}
            </div>
            <button type="button" className={`${actionButton} self-start`} onClick={onOpenPicker}>
              {t("drive.changeTrack")}
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
