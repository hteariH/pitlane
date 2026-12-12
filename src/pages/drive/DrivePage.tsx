import { useState } from "react";
import { GameFolderSetup } from "../../components/GameFolderSetup";
import { ContentPicker } from "../../components/ContentPicker";
import type { ContentKind } from "../../lib/api";
import { useDriveEditor } from "../../lib/drive";
import { parseTrackKey, trackKey } from "../../lib/library";
import { needsSetup, useSettings } from "../../lib/settings";
import { AssistsCard } from "./AssistsCard";
import { CarCard } from "./CarCard";
import { ConditionsCard } from "./ConditionsCard";
import { RecentSetups } from "./RecentSetups";
import { SessionPanel } from "./SessionPanel";
import { TrackCard } from "./TrackCard";

export function DrivePage() {
  const { data: settings } = useSettings();
  const { setup, update } = useDriveEditor();
  const [picker, setPicker] = useState<ContentKind | null>(null);

  if (!settings) return null;
  if (needsSetup(settings)) return <GameFolderSetup />;
  if (!setup) return null;

  return (
    <div className="mx-auto grid max-w-6xl gap-4 lg:grid-cols-[3fr_2fr]">
      <div className="flex flex-col gap-4">
        <CarCard setup={setup} onChange={update} onOpenPicker={() => setPicker("car")} />
        <TrackCard setup={setup} onOpenPicker={() => setPicker("track")} />
        <RecentSetups />
      </div>
      <div className="flex flex-col gap-4">
        <SessionPanel setup={setup} />
        <ConditionsCard setup={setup} onChange={update} />
        <AssistsCard setup={setup} onChange={update} />
      </div>
      <ContentPicker
        kind="car"
        open={picker === "car"}
        selectedKey={setup.carId ?? null}
        onClose={() => setPicker(null)}
        onPick={(id) => {
          update((s) => ({ ...s, carId: id, skinId: null }));
          setPicker(null);
        }}
      />
      <ContentPicker
        kind="track"
        open={picker === "track"}
        selectedKey={setup.trackId ? trackKey(setup.trackId, setup.layout) : null}
        onClose={() => setPicker(null)}
        onPick={(key) => {
          const { id, layout } = parseTrackKey(key);
          update((s) => ({ ...s, trackId: id, layout }));
          setPicker(null);
        }}
      />
    </div>
  );
}
