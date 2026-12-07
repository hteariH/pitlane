import { ChevronLeft, ChevronRight } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { DriveSetup } from "../../lib/api";
import { useCar } from "../../lib/library";
import { thumbUrl } from "../../lib/thumb";
import { actionButton } from "../library/details";
import { card } from "./fields";

const arrow =
  "absolute top-1/2 -translate-y-1/2 rounded-full bg-black/50 p-2 text-white hover:bg-black/70 focus-visible:outline focus-visible:outline-accent";

interface Props {
  setup: DriveSetup;
  onChange: (change: (s: DriveSetup) => DriveSetup) => void;
  onOpenPicker: () => void;
}

export function CarCard({ setup, onChange, onOpenPicker }: Props) {
  const { t } = useTranslation();
  const { data: car } = useCar(setup.carId ?? null);
  const skins = car?.skins ?? [];
  const index = Math.max(0, skins.findIndex((s) => s.id === setup.skinId));
  const skin = skins[index];
  const preview = thumbUrl(skin?.thumb ?? car?.summary.thumb ?? null);

  const cycle = (delta: number) => {
    if (skins.length === 0) return;
    const next = skins[(index + delta + skins.length) % skins.length];
    onChange((s) => ({ ...s, skinId: next.id }));
  };

  return (
    <section aria-labelledby="drive-car" className={card}>
      <h2 id="drive-car" className="text-sm font-semibold text-muted">
        {t("drive.car")}
      </h2>
      {!setup.carId ? (
        <button type="button" onClick={onOpenPicker} className="flex aspect-video items-center justify-center rounded-lg border border-dashed border-line text-lg hover:border-accent">
          {t("drive.chooseCar")}
        </button>
      ) : (
        <>
          <div className="relative aspect-video overflow-hidden rounded-lg bg-line">
            {preview && <img src={preview} alt="" className="h-full w-full object-cover" />}
            {skins.length > 1 && (
              <>
                <button type="button" aria-label={t("drive.previousSkin")} onClick={() => cycle(-1)} className={`${arrow} left-2`}>
                  <ChevronLeft size={20} aria-hidden />
                </button>
                <button type="button" aria-label={t("drive.nextSkin")} onClick={() => cycle(1)} className={`${arrow} right-2`}>
                  <ChevronRight size={20} aria-hidden />
                </button>
              </>
            )}
          </div>
          <div className="flex items-center justify-between gap-3">
            <div className="min-w-0">
              <p className="truncate text-lg font-semibold">{car?.summary.name ?? setup.carId}</p>
              {skin && (
                <p className="truncate text-sm text-muted">
                  {skin.name} · {t("drive.skinOf", { n: index + 1, total: skins.length })}
                </p>
              )}
            </div>
            <button type="button" className={actionButton} onClick={onOpenPicker}>
              {t("drive.changeCar")}
            </button>
          </div>
        </>
      )}
    </section>
  );
}
