import { Check, Lock, Star } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { ServerSummary } from "../../lib/api";

interface Props {
  servers: ServerSummary[];
  selectedId: string | null;
  loading: boolean;
  onSelect: (server: ServerSummary) => void;
  onToggleFavourite: (server: ServerSummary) => void;
}

export function ServerTable({ servers, selectedId, loading, onSelect, onToggleFavourite }: Props) {
  const { t } = useTranslation();

  if (servers.length === 0) {
    return (
      <p className="p-6 text-sm text-muted">
        {loading ? t("online.loadingList") : t("online.empty")}
      </p>
    );
  }

  return (
    <table aria-label={t("online.servers")} className="w-full border-collapse text-left text-sm">
      <thead className="sticky top-0 z-10 border-b border-line bg-panel text-xs text-muted">
        <tr>
          <th className="w-9 px-2 py-2 font-medium">
            <span className="sr-only">{t("online.favourite")}</span>
          </th>
          <th className="px-2 py-2 font-medium">{t("online.colName")}</th>
          <th className="px-2 py-2 font-medium">{t("online.colTrack")}</th>
          <th className="w-24 px-2 py-2 text-right font-medium">{t("online.colPlayers")}</th>
          <th className="w-20 px-2 py-2 text-right font-medium">{t("online.colPing")}</th>
          <th className="w-28 px-2 py-2 text-right font-medium">{t("online.colContent")}</th>
        </tr>
      </thead>
      <tbody className="divide-y divide-line">
        {servers.map((server) => {
          const active = server.id === selectedId;
          return (
            <tr
              key={server.id}
              aria-selected={active}
              onClick={() => onSelect(server)}
              className={`cursor-pointer transition-colors ${
                active ? "bg-accent/15" : "hover:bg-panel"
              }`}
            >
              <td className="px-2 py-2">
                <button
                  type="button"
                  aria-label={t("online.toggleFavourite", { name: server.name })}
                  aria-pressed={server.favourite}
                  onClick={(e) => {
                    e.stopPropagation();
                    onToggleFavourite(server);
                  }}
                  className={`rounded p-1 ${
                    server.favourite ? "text-accent" : "text-muted hover:text-text"
                  }`}
                >
                  <Star size={14} fill={server.favourite ? "currentColor" : "none"} aria-hidden />
                </button>
              </td>
              <td className="max-w-0 px-2 py-2">
                <button
                  type="button"
                  aria-label={server.name}
                  onClick={(e) => {
                    e.stopPropagation();
                    onSelect(server);
                  }}
                  className="flex w-full items-center gap-1.5 truncate text-left font-medium text-text outline-none focus-visible:underline"
                >
                  {server.password && (
                    <span title={t("online.passwordProtected")} className="shrink-0 text-muted">
                      <Lock size={12} aria-hidden />
                    </span>
                  )}
                  <span className="truncate">{server.name}</span>
                  {server.manual && (
                    <span className="shrink-0 rounded border border-line px-1 text-[10px] text-muted">
                      {t("online.manualBadge")}
                    </span>
                  )}
                  {(server.cspStatus === "missing" ||
                    server.cspStatus === "disabled" ||
                    server.cspStatus === "outdated" ||
                    server.cspStatus === "unknown") && (
                    <span
                      title={
                        server.cspRequired !== null
                          ? t("online.cspRequired", { version: server.cspRequired })
                          : undefined
                      }
                      className="shrink-0 rounded border border-accent px-1 text-[10px] text-accent"
                    >
                      {server.cspStatus === "disabled"
                        ? t("online.cspBadgeDisabled")
                        : server.cspStatus === "outdated"
                          ? t("online.cspBadgeOutdated")
                          : t("online.cspBadgeMissing")}
                    </span>
                  )}
                  {server.countryCode && (
                    <span className="shrink-0 text-xs text-muted">{server.countryCode}</span>
                  )}
                </button>
              </td>
              <td className="max-w-44 truncate px-2 py-2 text-muted">{server.trackName || "—"}</td>
              <td className="px-2 py-2 text-right tabular-nums">
                {server.clients}/{server.maxClients}
              </td>
              <td className="px-2 py-2 text-right tabular-nums text-muted">
                {server.pingMs !== null ? `${server.pingMs} ms` : "—"}
              </td>
              <td className="px-2 py-2 text-right text-xs">
                {server.hasAllContent ? (
                  <span className="inline-flex items-center gap-1 text-text">
                    <Check size={12} className="text-accent" aria-hidden />
                    {t("online.contentReady")}
                  </span>
                ) : (
                  <span className="text-accent">
                    {t("online.contentMissingCount", { n: server.missingCount })}
                  </span>
                )}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}
