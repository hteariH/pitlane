import { useTranslation } from "react-i18next";
import { trackKey, useSetFavourite, useTrack } from "../../lib/library";
import { thumbUrl } from "../../lib/thumb";
import { DetailsHeader, Fact } from "./details";
import { ManageActions, UserTags } from "./manage";

export function TrackDetails({ id, layout, onRemoved }: { id: string; layout: string; onRemoved: () => void }) {
  const { t } = useTranslation();
  const { data: track } = useTrack(id, layout);
  const favourite = useSetFavourite();
  if (!track) return null;
  const s = track.summary;
  return (
    <div className="flex flex-col gap-4 p-4">
      <DetailsHeader
        preview={thumbUrl(s.thumb)}
        title={s.name}
        subtitle={[track.city, s.country].filter(Boolean).join(", ")}
        hasProblem={s.hasProblem}
        favourite={s.favourite}
        onToggleFavourite={() => favourite.mutate({ kind: "track", id: trackKey(s.id, s.layout), on: !s.favourite })}
        dir={track.dir}
      />
      <ManageActions kind="track" id={s.id} name={s.name} origin={s.origin} onRemoved={onRemoved} />
      <dl className="flex flex-col gap-1">
        <Fact label={t("library.length")} value={track.length} />
        <Fact label={t("library.pitboxes")} value={track.pitboxes} />
        <Fact label={t("library.city")} value={track.city} />
        <Fact label={t("library.author")} value={track.author} />
      </dl>
      <UserTags kind="track" id={trackKey(s.id, s.layout)} />
    </div>
  );
}
