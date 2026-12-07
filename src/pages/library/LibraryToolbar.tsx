import { RefreshCw, Star } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { ContentKind, Facets, LibraryQuery, Origin } from "../../lib/api";

interface Props {
  kind: ContentKind;
  query: LibraryQuery;
  facets: Facets | undefined;
  onChange: (q: LibraryQuery) => void;
  onRescan?: () => void;
  scanning?: boolean;
  autoFocusSearch?: boolean;
}

const control = "rounded-md border border-line bg-panel px-2 py-1.5 text-sm text-text outline-none focus:border-accent";

function FacetSelect(props: { id: string; label: string; value?: string | null; options: string[]; onChange: (v: string | null) => void }) {
  const { t } = useTranslation();
  // Keep an active filter value selectable/clearable even when the facets no longer list it.
  const options = props.value && !props.options.includes(props.value) ? [...props.options, props.value] : props.options;
  return (
    <label htmlFor={props.id} className="flex items-center gap-1.5 text-xs text-muted">
      {props.label}
      <select
        id={props.id}
        className={control}
        value={props.value ?? ""}
        onChange={(e) => props.onChange(e.target.value || null)}
      >
        <option value="">{t("library.any")}</option>
        {options.map((o) => (
          <option key={o} value={o}>
            {o}
          </option>
        ))}
      </select>
    </label>
  );
}

export function LibraryToolbar({ kind, query, facets, onChange, onRescan, scanning, autoFocusSearch }: Props) {
  const { t } = useTranslation();
  const set = (patch: Partial<LibraryQuery>) => onChange({ ...query, ...patch });
  return (
    <div className="flex flex-wrap items-center gap-3 border-b border-line px-4 py-3">
      <input
        type="search"
        aria-label={t("library.search")}
        placeholder={t("library.search")}
        className={`${control} w-56`}
        autoFocus={autoFocusSearch}
        value={query.search}
        onChange={(e) => set({ search: e.target.value })}
      />
      {kind === "car" ? (
        <>
          <FacetSelect id="lib-brand" label={t("library.brand")} value={query.brand} options={facets?.brands ?? []} onChange={(brand) => set({ brand })} />
          <FacetSelect id="lib-class" label={t("library.class")} value={query.class} options={facets?.classes ?? []} onChange={(v) => set({ class: v })} />
        </>
      ) : (
        <FacetSelect id="lib-country" label={t("library.country")} value={query.country} options={facets?.countries ?? []} onChange={(country) => set({ country })} />
      )}
      <FacetSelect id="lib-tag" label={t("library.tag")} value={query.tag} options={facets?.tags ?? []} onChange={(tag) => set({ tag })} />
      {((facets?.userTags.length ?? 0) > 0 || query.userTag) && (
        <FacetSelect id="lib-user-tag" label={t("library.myTag")} value={query.userTag} options={facets?.userTags ?? []} onChange={(userTag) => set({ userTag })} />
      )}
      <label htmlFor="lib-source" className="flex items-center gap-1.5 text-xs text-muted">
        {t("library.source")}
        <select
          id="lib-source"
          className={control}
          value={query.origin ?? ""}
          onChange={(e) => set({ origin: (e.target.value || null) as Origin | null })}
        >
          <option value="">{t("library.any")}</option>
          <option value="kunos">{t("library.sourceKunos")}</option>
          <option value="mod">{t("library.sourceMod")}</option>
        </select>
      </label>
      <button
        type="button"
        aria-pressed={query.favouritesOnly}
        onClick={() => set({ favouritesOnly: !query.favouritesOnly })}
        className={`${control} inline-flex items-center gap-1.5 ${query.favouritesOnly ? "border-accent" : ""}`}
      >
        <Star size={14} aria-hidden className={query.favouritesOnly ? "fill-accent text-accent" : ""} />
        {t("library.favourites")}
      </button>
      <div className="flex-1" />
      {onRescan && (
        <button type="button" onClick={onRescan} disabled={scanning ?? false} className={`${control} inline-flex items-center gap-1.5 disabled:opacity-50`}>
          <RefreshCw size={14} aria-hidden className={scanning ? "animate-spin" : ""} />
          {t("library.rescan")}
        </button>
      )}
    </div>
  );
}
