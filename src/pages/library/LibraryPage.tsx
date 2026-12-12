import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { ContentKind, LibraryQuery } from "../../lib/api";
import { EMPTY_QUERY, trackKey, useCars, useFacets, useScanStatus, useStartScan, useTracks } from "../../lib/library";
import { needsSetup, useSettings } from "../../lib/settings";
import { GameFolderSetup } from "../../components/GameFolderSetup";
import { CarDetails } from "./CarDetails";
import { ContentGrid } from "./ContentGrid";
import { carItems, trackItems } from "./gridItems";
import { LibraryToolbar } from "./LibraryToolbar";
import { TrackDetails } from "./TrackDetails";

export function LibraryPage() {
  const { t } = useTranslation();
  const { data: settings } = useSettings();
  const [kind, setKind] = useState<ContentKind>("car");
  const [queries, setQueries] = useState<Record<ContentKind, LibraryQuery>>({ car: EMPTY_QUERY, track: EMPTY_QUERY });
  const [selected, setSelected] = useState<Record<ContentKind, string | null>>({ car: null, track: null });
  const query = queries[kind];
  const cars = useCars(queries.car);
  const tracks = useTracks(queries.track);
  const facets = useFacets(kind);
  const scan = useScanStatus();
  const startScan = useStartScan();

  if (!settings) return null;
  if (needsSetup(settings)) return <GameFolderSetup />;

  const items = kind === "car" ? carItems(cars.data ?? []) : trackItems(tracks.data ?? []);

  const selectedKey = selected[kind];
  const selectedTrack = kind === "track" ? (tracks.data ?? []).find((tr) => trackKey(tr.id, tr.layout) === selectedKey) : undefined;
  const clearSelection = (k: ContentKind) => setSelected((s) => ({ ...s, [k]: null }));
  const tab = (k: ContentKind, label: string) => (
    <button
      type="button"
      role="tab"
      aria-selected={kind === k}
      onClick={() => setKind(k)}
      className={`border-b-2 px-4 py-2 text-sm ${kind === k ? "border-accent text-text" : "border-transparent text-muted hover:text-text"}`}
    >
      {label}
    </button>
  );

  return (
    <section className="-m-6 flex h-[calc(100%+3rem)] min-h-0">
      <div className="flex min-w-0 flex-1 flex-col">
        <div role="tablist" className="flex items-end gap-1 border-b border-line px-4 pt-3">
          {tab("car", t("library.cars"))}
          {tab("track", t("library.tracks"))}
          <div className="flex-1" />
          <span className="pb-2 text-xs text-muted">{t("library.items", { n: items.length })}</span>
        </div>
        <LibraryToolbar
          kind={kind}
          query={query}
          facets={facets.data}
          onChange={(q) => setQueries((qs) => ({ ...qs, [kind]: q }))}
          onRescan={() => startScan.mutate()}
          scanning={scan.data?.running ?? false}
        />
        <div className="min-h-0 flex-1 overflow-auto">
          <ContentGrid
            label={kind === "car" ? t("library.cars") : t("library.tracks")}
            items={items}
            selectedKey={selectedKey}
            onSelect={(key) => setSelected((s) => ({ ...s, [kind]: key }))}
          />
        </div>
      </div>
      <aside className="w-96 shrink-0 overflow-auto border-l border-line bg-panel">
        {kind === "car" && selectedKey ? (
          <CarDetails key={selectedKey} id={selectedKey} onRemoved={() => clearSelection("car")} />
        ) : selectedTrack ? (
          <TrackDetails key={selectedKey} id={selectedTrack.id} layout={selectedTrack.layout} onRemoved={() => clearSelection("track")} />
        ) : (
          <p className="p-6 text-sm text-muted">{t("library.selectHint")}</p>
        )}
      </aside>
    </section>
  );
}
