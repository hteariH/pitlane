import { useNavigate } from "@tanstack/react-router";
import { error as logError } from "@tauri-apps/plugin-log";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AlertTriangle, Check, ExternalLink, Play, RefreshCw, Star, Trash2, Users } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { ServerSummary } from "../../lib/api";
import { isCspJobBusy, useCspJobStatus, useSetCspEnabled } from "../../lib/csp";
import { isBusy as isGameBusy, useGameStatus } from "../../lib/drive";
import { isModBusy, useModStatus } from "../../lib/mods";
import {
  formatDurationSeconds,
  useJoinServer,
  useOnlineIdentity,
  useRemoveManualServer,
  useServerDetails,
  useSetServerFavourite,
} from "../../lib/online";

interface Props {
  server: ServerSummary;
  onRemoved: () => void;
}

const inputClass =
  "w-full rounded-md border border-line bg-bg px-2.5 py-1.5 text-sm text-text outline-none focus:border-accent";

function openSafeUrl(url: string) {
  if (!/^https?:\/\//i.test(url)) return;
  void openUrl(url).catch((e: unknown) => void logError(`opening download URL failed: ${String(e)}`));
}

export function ServerDetailsPane({ server, onRemoved }: Props) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const detailsQuery = useServerDetails(server.ip, server.httpPort);
  const identity = useOnlineIdentity();
  const game = useGameStatus();
  const modStatus = useModStatus();
  const cspJob = useCspJobStatus();
  const join = useJoinServer();
  const setFav = useSetServerFavourite();
  const removeManual = useRemoveManualServer();
  const setCspEnabled = useSetCspEnabled();

  const details = detailsQuery.data;
  const summary = details?.summary ?? server;
  const ownedFreeCars = (details?.freeCars ?? []).filter((c) => c.owned);
  const [selectedCarId, setSelectedCarId] = useState<string>("");
  const [selectedSkin, setSelectedSkin] = useState<string>("");
  const [password, setPassword] = useState("");

  const effectiveCar =
    ownedFreeCars.find((c) => c.carId === selectedCarId) ?? ownedFreeCars[0] ?? null;
  const skins = effectiveCar?.skins ?? [];
  const effectiveSkin =
    selectedSkin && skins.includes(selectedSkin) ? selectedSkin : (skins[0] ?? "");

  const gameBusy = isGameBusy(game.data);
  const modBusy = isModBusy(modStatus.data) || isCspJobBusy(cspJob.data);
  const canJoin = Boolean(
    details &&
      details.summary.hasAllContent &&
      details.hasTrack &&
      details.summary.udpPort > 0 &&
      effectiveCar &&
      !gameBusy &&
      !modBusy &&
      !setCspEnabled.isPending &&
      !join.isPending,
  );

  const handleJoin = () => {
    if (!details || !effectiveCar) return;
    join.mutate({
      ip: details.summary.ip,
      httpPort: details.summary.httpPort,
      udpPort: details.summary.udpPort,
      serverName: details.summary.name,
      trackId: details.trackId,
      layout: details.layout,
      carId: effectiveCar.carId,
      skinId: effectiveSkin,
      password,
    });
  };

  return (
    <div className="flex flex-col gap-4 p-4">
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <h2 className="truncate text-base font-semibold">{summary.name}</h2>
          <p className="text-xs text-muted">
            {summary.id}
            {summary.country ? ` · ${summary.country}` : ""}
            {summary.pingMs !== null ? ` · ${summary.pingMs} ms` : ""}
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            aria-label={t("online.toggleFavourite", { name: summary.name })}
            aria-pressed={summary.favourite}
            onClick={() =>
              setFav.mutate({
                ip: summary.ip,
                httpPort: summary.httpPort,
                name: summary.name,
                on: !summary.favourite,
              })
            }
            className={`rounded-md border border-line p-1.5 ${
              summary.favourite ? "text-accent" : "text-muted hover:text-text"
            }`}
          >
            <Star size={14} fill={summary.favourite ? "currentColor" : "none"} aria-hidden />
          </button>
          <button
            type="button"
            aria-label={t("online.refreshDetails")}
            disabled={detailsQuery.isFetching}
            onClick={() => void detailsQuery.refetch()}
            className="rounded-md border border-line p-1.5 text-muted hover:text-text disabled:opacity-50"
          >
            <RefreshCw size={14} className={detailsQuery.isFetching ? "animate-spin" : ""} aria-hidden />
          </button>
          {summary.manual && (
            <button
              type="button"
              aria-label={t("online.removeServer")}
              disabled={removeManual.isPending}
              onClick={() => removeManual.mutate(summary.id, { onSuccess: onRemoved })}
              className="rounded-md border border-line p-1.5 text-muted hover:text-accent disabled:opacity-50"
            >
              <Trash2 size={14} aria-hidden />
            </button>
          )}
        </div>
      </div>

      {detailsQuery.isLoading && <p className="text-sm text-muted">{t("online.loadingDetails")}</p>}
      {detailsQuery.error && (
        <p role="alert" className="text-sm text-accent">
          {detailsQuery.error.message}
        </p>
      )}
      {details?.warning && (
        <p role="status" className="rounded-md border border-line bg-bg px-3 py-2 text-xs text-muted">
          {t("online.partialDetails", { detail: details.warning })}
        </p>
      )}

      {details && (
        <>
          <div className="flex flex-col gap-1 rounded-lg border border-line bg-bg p-3 text-xs">
            <div className="flex justify-between gap-2">
              <span className="text-muted">{t("online.colTrack")}</span>
              <span className="truncate font-medium text-text">{summary.trackName || details.trackId}</span>
            </div>
            <div className="flex justify-between gap-2">
              <span className="text-muted">{t("online.colPlayers")}</span>
              <span className="tabular-nums text-text">
                {summary.clients} / {summary.maxClients}
              </span>
            </div>
            {details.timeLeftSeconds > 0 && (
              <div className="flex justify-between gap-2">
                <span className="text-muted">{t("online.timeLeft")}</span>
                <span className="tabular-nums text-text">{formatDurationSeconds(details.timeLeftSeconds)}</span>
              </div>
            )}
            {(details.ambientTemp !== null || details.roadTemp !== null || details.grip !== null) && (
              <div className="flex justify-between gap-2">
                <span className="text-muted">{t("online.conditions")}</span>
                <span className="text-text">
                  {[
                    details.ambientTemp !== null ? `${Math.round(details.ambientTemp)}°C` : null,
                    details.roadTemp !== null ? `${Math.round(details.roadTemp)}°C` : null,
                  ]
                    .filter(Boolean)
                    .join(" / ")}
                  {details.grip !== null
                    ? `${details.ambientTemp !== null || details.roadTemp !== null ? " · " : ""}${Math.round(details.grip)}%`
                    : ""}
                </span>
              </div>
            )}
            {identity.data && (
              <div className="flex justify-between gap-2">
                <span className="text-muted">{t("online.joiningAs")}</span>
                <span className="truncate text-text">{identity.data.name}</span>
              </div>
            )}
          </div>

          {details.sessions.length > 0 && (
            <div className="flex flex-col gap-1.5">
              <h3 className="text-xs font-semibold text-muted">{t("online.sessions")}</h3>
              <ul aria-label={t("online.sessions")} className="flex flex-wrap gap-1.5">
                {details.sessions.map((s, i) => (
                  <li
                    key={`${s.kind}-${i}`}
                    className={`rounded-md border px-2 py-1 text-xs ${
                      s.active
                        ? "border-accent bg-accent text-accent-text"
                        : "border-line bg-bg text-muted"
                    }`}
                  >
                    {t(`online.session.${s.kind}`)}
                    {s.laps > 0
                      ? ` · ${t("online.laps", { n: s.laps })}`
                      : s.durationSeconds > 0
                        ? ` · ${formatDurationSeconds(s.durationSeconds)}`
                        : ""}
                  </li>
                ))}
              </ul>
            </div>
          )}

          {details.description && (
            <p className="whitespace-pre-line rounded-lg border border-line bg-bg p-3 text-xs text-muted">
              {details.description}
            </p>
          )}

          {details.cspRequired !== null && (() => {
            const installedLabel =
              details.installedCspVersion && details.installedCspBuild !== null
                ? t("mods.csp.versionBuild", {
                    version: details.installedCspVersion,
                    build: details.installedCspBuild,
                  })
                : details.installedCspVersion
                  ? t("mods.csp.versionOnly", { version: details.installedCspVersion })
                  : details.installedCspBuild !== null
                    ? t("mods.csp.buildOnly", { build: details.installedCspBuild })
                    : null;
            const isOk = details.cspStatus === "ok";
            return (
              <div className="flex flex-col gap-2 rounded-lg border border-line bg-bg p-3 text-xs">
                <div className="flex items-start gap-2">
                  {isOk ? (
                    <Check size={14} className="mt-0.5 shrink-0 text-accent" aria-hidden />
                  ) : (
                    <AlertTriangle size={14} className="mt-0.5 shrink-0 text-accent" aria-hidden />
                  )}
                  <div className="min-w-0 flex-1">
                    <p className="font-medium text-text">
                      {t("online.cspRequired", { version: details.cspRequired })}
                    </p>
                    <p className="text-muted">
                      {details.cspStatus === "ok" && installedLabel
                        ? t("online.cspOk", { installed: installedLabel })
                        : details.cspStatus === "disabled"
                          ? installedLabel
                            ? t("online.cspDisabled", { installed: installedLabel })
                            : t("online.cspDisabledNoVersion")
                          : details.cspStatus === "outdated" && installedLabel
                            ? t("online.cspOutdated", { installed: installedLabel })
                            : details.cspStatus === "missing"
                              ? t("online.cspMissing")
                              : t("online.cspUnknown")}
                    </p>
                  </div>
                  {details.cspStatus === "disabled" && (
                    <button
                      type="button"
                      disabled={gameBusy || modBusy || setCspEnabled.isPending}
                      onClick={() => setCspEnabled.mutate(true)}
                      className="shrink-0 rounded-md border border-accent px-2 py-1 text-xs font-medium text-accent hover:bg-accent/10 disabled:opacity-50"
                    >
                      {setCspEnabled.isPending ? t("online.cspEnabling") : t("online.cspEnable")}
                    </button>
                  )}
                  {(details.cspStatus === "missing" ||
                    details.cspStatus === "outdated" ||
                    details.cspStatus === "unknown") && (
                    <button
                      type="button"
                      onClick={() => void navigate({ to: "/mods" })}
                      className="shrink-0 rounded-md border border-accent px-2 py-1 text-xs font-medium text-accent hover:bg-accent/10"
                    >
                      {details.cspStatus === "missing"
                        ? t("online.cspInstall")
                        : details.cspStatus === "outdated"
                          ? t("online.cspUpdate")
                          : t("online.cspManage")}
                    </button>
                  )}
                </div>
                {setCspEnabled.error && (
                  <p role="alert" className="text-xs text-accent">
                    {setCspEnabled.error.message}
                  </p>
                )}
              </div>
            );
          })()}

          {details.missing.length > 0 && (
            <div className="flex flex-col gap-2 rounded-lg border border-line bg-bg p-3">
              <h3 className="text-xs font-semibold text-accent">{t("online.missingContent")}</h3>
              <ul aria-label={t("online.missingContent")} className="flex flex-col gap-1.5 text-xs">
                {details.missing.map((item) => (
                  <li key={`${item.kind}:${item.id}`} className="flex items-center justify-between gap-2">
                    <span className="truncate text-text">
                      <span className="text-muted">{t(`online.missingKind.${item.kind}`)}: </span>
                      {item.id}
                      {item.version ? ` (${item.version})` : ""}
                    </span>
                    {item.downloadUrl ? (
                      <button
                        type="button"
                        onClick={() => openSafeUrl(item.downloadUrl!)}
                        className="inline-flex shrink-0 items-center gap-1 text-accent hover:underline"
                      >
                        {t("online.download")}
                        <ExternalLink size={12} aria-hidden />
                      </button>
                    ) : (
                      <span className="shrink-0 text-muted">{t("online.noDownloadLink")}</span>
                    )}
                  </li>
                ))}
              </ul>
            </div>
          )}

          <div className="flex flex-col gap-2.5 rounded-lg border border-line bg-bg p-3">
            <h3 className="text-xs font-semibold text-muted">{t("online.joinSection")}</h3>
            {ownedFreeCars.length > 0 ? (
              <>
                <label className="flex flex-col gap-1 text-xs text-muted">
                  {t("online.chooseCar")}
                  <select
                    aria-label={t("online.chooseCar")}
                    value={effectiveCar?.carId ?? ""}
                    onChange={(e) => {
                      setSelectedCarId(e.target.value);
                      setSelectedSkin("");
                    }}
                    className={inputClass}
                  >
                    {ownedFreeCars.map((slot) => (
                      <option key={slot.carId} value={slot.carId}>
                        {slot.carName}
                        {slot.freeSlots > 0 ? ` (${t("online.freeSlots", { n: slot.freeSlots })})` : ""}
                      </option>
                    ))}
                  </select>
                </label>

                {skins.length > 0 && (
                  <label className="flex flex-col gap-1 text-xs text-muted">
                    {t("online.chooseSkin")}
                    <select
                      aria-label={t("online.chooseSkin")}
                      value={effectiveSkin}
                      onChange={(e) => setSelectedSkin(e.target.value)}
                      className={inputClass}
                    >
                      {skins.map((skin) => (
                        <option key={skin} value={skin}>
                          {skin}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
              </>
            ) : (
              <p className="text-xs text-muted">{t("online.noFreeOwnedCars")}</p>
            )}

            {summary.password && (
              <label className="flex flex-col gap-1 text-xs text-muted">
                {t("online.password")}
                <input
                  type="password"
                  aria-label={t("online.password")}
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  className={inputClass}
                />
              </label>
            )}

            {join.error && (
              <p role="alert" className="text-xs text-accent">
                {join.error.message}
              </p>
            )}
            {game.data?.phase === "failed" && game.data.error && (
              <p role="alert" className="text-xs text-accent">
                {game.data.error}
              </p>
            )}

            <button
              type="button"
              disabled={!canJoin}
              onClick={handleJoin}
              className="inline-flex items-center justify-center gap-1.5 rounded-md bg-accent px-3 py-2 text-sm font-medium text-accent-text hover:opacity-90 disabled:opacity-50"
            >
              <Play size={15} aria-hidden />
              {gameBusy ? t("online.inGame") : t("online.join")}
            </button>

            {!details.summary.hasAllContent && (
              <p className="text-xs text-muted">{t("online.needContentToJoin")}</p>
            )}
          </div>

          <div className="flex flex-col gap-1.5">
            <h3 className="inline-flex items-center gap-1.5 text-xs font-semibold text-muted">
              <Users size={13} aria-hidden />
              {t("online.playersHeading", { n: details.players.length })}
            </h3>
            {details.players.length === 0 ? (
              <p className="text-xs text-muted">{t("online.noPlayers")}</p>
            ) : (
              <ul aria-label={t("online.players")} className="flex flex-col divide-y divide-line rounded-lg border border-line bg-bg">
                {details.players.map((p, idx) => (
                  <li key={`${p.name}-${p.carId}-${idx}`} className="flex items-center justify-between gap-2 px-3 py-1.5 text-xs">
                    <span className="truncate font-medium text-text">
                      {p.name}
                      {p.team ? <span className="text-muted"> · {p.team}</span> : null}
                    </span>
                    <span className="truncate text-muted">{p.carName}</span>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </>
      )}

      {removeManual.error && (
        <p role="alert" className="text-xs text-accent">
          {removeManual.error.message}
        </p>
      )}
      {setFav.error && (
        <p role="alert" className="text-xs text-accent">
          {setFav.error.message}
        </p>
      )}
    </div>
  );
}
