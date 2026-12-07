import { AlertTriangle, Star } from "lucide-react";
import { useTranslation } from "react-i18next";
import { thumbUrl } from "../../lib/thumb";

export interface GridItem {
  key: string;
  name: string;
  subtitle?: string | null;
  thumb?: string | null;
  favourite: boolean;
  hasProblem: boolean;
}

interface Props {
  label: string;
  items: GridItem[];
  selectedKey: string | null;
  onSelect: (key: string) => void;
}

export function ContentGrid({ label, items, selectedKey, onSelect }: Props) {
  const { t } = useTranslation();
  if (items.length === 0) return <p className="p-6 text-muted">{t("library.empty")}</p>;
  return (
    <ul aria-label={label} className="grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-3 p-4">
      {items.map((item) => {
        const src = thumbUrl(item.thumb);
        const selected = item.key === selectedKey;
        const describedBy = [item.favourite && `${item.key}-fav`, item.hasProblem && `${item.key}-problem`]
          .filter(Boolean)
          .join(" ");
        return (
          <li key={item.key} style={{ contentVisibility: "auto", containIntrinsicSize: "auto 160px" }}>
            <button
              type="button"
              aria-label={item.name}
              aria-describedby={describedBy || undefined}
              onClick={() => onSelect(item.key)}
              className={`flex w-full flex-col overflow-hidden rounded-lg border bg-panel text-left hover:border-accent ${
                selected ? "border-accent" : "border-line"
              }`}
            >
              <div className="relative aspect-video w-full bg-line">
                {src && <img src={src} alt="" loading="lazy" className="h-full w-full object-cover" />}
                {item.favourite && (
                  <Star size={16} className="absolute top-2 right-2 fill-accent text-accent" aria-hidden />
                )}
                {item.hasProblem && (
                  <AlertTriangle size={16} className="absolute top-2 left-2 text-accent" aria-hidden />
                )}
              </div>
              {item.favourite && (
                <span id={`${item.key}-fav`} className="sr-only">
                  {t("library.favouriteMarker")}
                </span>
              )}
              {item.hasProblem && (
                <span id={`${item.key}-problem`} className="sr-only">
                  {t("library.problemMarker")}
                </span>
              )}
              <div className="px-3 py-2">
                <div className="truncate text-sm font-medium">{item.name}</div>
                {item.subtitle && <div className="truncate text-xs text-muted">{item.subtitle}</div>}
              </div>
            </button>
          </li>
        );
      })}
    </ul>
  );
}
