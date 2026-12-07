import { X } from "lucide-react";
import { useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import type { ContentKind, LibraryQuery } from "../lib/api";
import { EMPTY_QUERY, useCars, useFacets, useTracks } from "../lib/library";
import { ContentGrid } from "../pages/library/ContentGrid";
import { carItems, trackItems } from "../pages/library/gridItems";
import { LibraryToolbar } from "../pages/library/LibraryToolbar";

interface Props {
  kind: ContentKind;
  open: boolean;
  selectedKey: string | null;
  onPick: (key: string) => void;
  onClose: () => void;
}

export function ContentPicker(props: Props) {
  if (!props.open) return null;
  return <PickerDialog {...props} />;
}

function PickerDialog({ kind, selectedKey, onPick, onClose }: Props) {
  const { t } = useTranslation();
  const [query, setQuery] = useState<LibraryQuery>(EMPTY_QUERY);
  const [activeKey, setActiveKey] = useState<string | null>(selectedKey);
  const cars = useCars(query, kind === "car");
  const tracks = useTracks(query, kind === "track");
  const facets = useFacets(kind);
  const items = kind === "car" ? carItems(cars.data ?? []) : trackItems(tracks.data ?? []);
  const title = kind === "car" ? t("picker.cars") : t("picker.tracks");

  const move = (delta: number) => {
    if (items.length === 0) return;
    const index = items.findIndex((i) => i.key === activeKey);
    const next = index < 0 ? 0 : Math.min(items.length - 1, Math.max(0, index + delta));
    setActiveKey(items[next].key);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const target = e.target as HTMLElement;
    const isField = ["INPUT", "SELECT", "TEXTAREA"].includes(target.tagName);
    const isSearch = target.tagName === "INPUT" && (target as HTMLInputElement).type === "search";
    if (e.key === "Escape") {
      if (target.tagName === "SELECT") return;
      e.preventDefault();
      onClose();
    } else if (e.key === "ArrowDown" || (e.key === "ArrowRight" && !isField)) {
      if (isField && !isSearch) return;
      e.preventDefault();
      move(1);
    } else if (e.key === "ArrowUp" || (e.key === "ArrowLeft" && !isField)) {
      if (isField && !isSearch) return;
      e.preventDefault();
      move(-1);
    } else if (e.key === "Enter" && target.tagName === "INPUT") {
      e.preventDefault();
      const picked = items.find((i) => i.key === activeKey) ?? items[0];
      if (picked) onPick(picked.key);
    }
  };

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/60 p-8" onKeyDown={onKeyDown}>
      <div
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className="flex h-full max-h-[48rem] w-full max-w-5xl flex-col overflow-hidden rounded-xl border border-line bg-bg"
      >
        <div className="flex items-center justify-between border-b border-line px-4 py-3">
          <h2 className="text-lg font-semibold">{title}</h2>
          <button type="button" aria-label={t("common.close")} onClick={onClose} className="rounded p-1 hover:bg-panel">
            <X size={18} aria-hidden />
          </button>
        </div>
        <LibraryToolbar kind={kind} query={query} facets={facets.data} onChange={setQuery} autoFocusSearch />
        <div className="min-h-0 flex-1 overflow-auto">
          <ContentGrid label={title} items={items} selectedKey={activeKey} onSelect={onPick} />
        </div>
      </div>
    </div>
  );
}
