import { Plus, RefreshCw, Search } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { ServerQuery, ServerSort } from "../../lib/api";

interface Props {
  query: ServerQuery;
  countries: string[];
  busy: boolean;
  onChange: (next: ServerQuery) => void;
  onRefresh: () => void;
  onOpenAdd: () => void;
}

const selectClass =
  "rounded-md border border-line bg-panel px-2.5 py-1.5 text-xs text-text outline-none focus:border-accent";

export function OnlineToolbar({ query, countries, busy, onChange, onRefresh, onOpenAdd }: Props) {
  const { t } = useTranslation();

  const toggleChip = (active: boolean, label: string, onClick: () => void) => (
    <button
      type="button"
      aria-pressed={active}
      onClick={onClick}
      className={`rounded-md border px-2.5 py-1.5 text-xs transition-colors ${
        active
          ? "border-accent bg-accent text-accent-text"
          : "border-line bg-panel text-muted hover:text-text"
      }`}
    >
      {label}
    </button>
  );

  const countryOptions =
    query.country && !countries.includes(query.country)
      ? [query.country, ...countries]
      : countries;

  return (
    <div className="flex flex-wrap items-center gap-2 border-b border-line px-4 py-2.5">
      <div className="relative min-w-48 flex-1">
        <Search size={14} className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-muted" aria-hidden />
        <input
          type="search"
          aria-label={t("online.search")}
          placeholder={t("online.search")}
          value={query.search}
          onChange={(e) => onChange({ ...query, search: e.target.value })}
          className="w-full rounded-md border border-line bg-bg py-1.5 pr-2.5 pl-8 text-xs text-text outline-none focus:border-accent"
        />
      </div>

      {toggleChip(query.haveAllContent, t("online.filterMyContent"), () =>
        onChange({ ...query, haveAllContent: !query.haveAllContent }),
      )}
      {toggleChip(query.noPassword, t("online.filterNoPassword"), () =>
        onChange({ ...query, noPassword: !query.noPassword }),
      )}
      {toggleChip(query.nonEmpty, t("online.filterNonEmpty"), () =>
        onChange({ ...query, nonEmpty: !query.nonEmpty }),
      )}
      {toggleChip(query.favouritesOnly, t("online.filterFavourites"), () =>
        onChange({ ...query, favouritesOnly: !query.favouritesOnly }),
      )}

      {countryOptions.length > 0 && (
        <select
          aria-label={t("online.country")}
          value={query.country ?? ""}
          onChange={(e) => onChange({ ...query, country: e.target.value || null })}
          className={selectClass}
        >
          <option value="">{t("online.anyCountry")}</option>
          {countryOptions.map((c) => (
            <option key={c} value={c}>
              {c}
            </option>
          ))}
        </select>
      )}

      <select
        aria-label={t("online.sort")}
        value={query.sort}
        onChange={(e) => onChange({ ...query, sort: e.target.value as ServerSort })}
        className={selectClass}
      >
        <option value="players">{t("online.sortPlayers")}</option>
        <option value="ping">{t("online.sortPing")}</option>
        <option value="name">{t("online.sortName")}</option>
      </select>

      <button
        type="button"
        onClick={onOpenAdd}
        className="inline-flex items-center gap-1 rounded-md border border-line bg-panel px-2.5 py-1.5 text-xs text-text hover:border-accent"
      >
        <Plus size={14} aria-hidden />
        {t("online.addByIp")}
      </button>

      <button
        type="button"
        disabled={busy}
        onClick={onRefresh}
        className="inline-flex items-center gap-1 rounded-md border border-line bg-panel px-2.5 py-1.5 text-xs text-text hover:border-accent disabled:opacity-50"
      >
        <RefreshCw size={14} className={busy ? "animate-spin" : ""} aria-hidden />
        {t("online.refresh")}
      </button>
    </div>
  );
}
