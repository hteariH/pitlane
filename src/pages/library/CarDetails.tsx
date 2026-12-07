import { useTranslation } from "react-i18next";
import { useCar, useSetFavourite } from "../../lib/library";
import { thumbUrl } from "../../lib/thumb";
import { DetailsHeader, Fact } from "./details";
import { ManageActions, UserTags } from "./manage";

export function CarDetails({ id, onRemoved }: { id: string; onRemoved: () => void }) {
  const { t } = useTranslation();
  const { data: car } = useCar(id);
  const favourite = useSetFavourite();
  if (!car) return null;
  const s = car.summary;
  return (
    <div className="flex flex-col gap-4 p-4">
      <DetailsHeader
        preview={thumbUrl(s.thumb)}
        title={s.name}
        subtitle={[s.brand, s.class].filter(Boolean).join(" · ")}
        hasProblem={s.hasProblem}
        favourite={s.favourite}
        onToggleFavourite={() => favourite.mutate({ kind: "car", id: s.id, on: !s.favourite })}
        dir={car.dir}
      />
      <ManageActions kind="car" id={s.id} name={s.name} origin={s.origin} onRemoved={onRemoved} />
      <dl className="flex flex-col gap-1">
        <Fact label={t("library.power")} value={car.specs.bhp} />
        <Fact label={t("library.torque")} value={car.specs.torque} />
        <Fact label={t("library.weight")} value={car.specs.weight} />
        <Fact label={t("library.topSpeed")} value={car.specs.topspeed} />
        <Fact label={t("library.year")} value={car.year} />
        <Fact label={t("library.author")} value={car.author} />
      </dl>
      {car.tags.length > 0 && (
        <div className="flex flex-wrap gap-1">
          {car.tags.map((tag) => (
            <span key={tag} className="rounded bg-line px-2 py-0.5 text-xs text-muted">
              {tag}
            </span>
          ))}
        </div>
      )}
      <UserTags kind="car" id={s.id} />
      <div>
        <h3 className="mb-2 text-sm font-semibold">{t("library.skins")}</h3>
        <ul className="grid grid-cols-3 gap-2">
          {car.skins.map((skin) => {
            const src = thumbUrl(skin.thumb);
            return (
              <li key={skin.id} className="overflow-hidden rounded border border-line">
                <div className="aspect-video bg-line">{src && <img src={src} alt="" loading="lazy" className="h-full w-full object-cover" />}</div>
                <div className="truncate px-1.5 py-1 text-xs">{skin.name}</div>
              </li>
            );
          })}
        </ul>
      </div>
    </div>
  );
}
