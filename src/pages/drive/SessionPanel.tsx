import { Play } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { DriveSetup, GameStatus } from "../../lib/api";
import { isCspJobBusy, useCspJobStatus } from "../../lib/csp";
import { isBusy, useClearGameStatus, useGameStatus, useLaunchGame } from "../../lib/drive";
import { formatLapTime } from "../../lib/format";
import { isModBusy, useModStatus } from "../../lib/mods";
import { actionButton } from "../library/details";
import { card } from "./fields";

function LogTail({ lines }: { lines: string[] }) {
  const { t } = useTranslation();
  if (lines.length === 0) return null;
  return (
    <details className="text-sm">
      <summary className="cursor-pointer text-muted">{t("drive.gameLog")}</summary>
      <pre className="mt-2 max-h-48 overflow-auto rounded bg-bg p-2 text-xs whitespace-pre-wrap">{lines.join("\n")}</pre>
    </details>
  );
}

function Results({ status, onDismiss }: { status: GameStatus; onDismiss: () => void }) {
  const { t } = useTranslation();
  const s = status.summary;
  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center justify-between">
        <h3 className="font-semibold">{t("drive.results")}</h3>
        <button type="button" className={actionButton} onClick={onDismiss}>
          {t("common.close")}
        </button>
      </div>
      {!s ? (
        <>
          <p className="text-sm text-muted">{t("drive.noResults")}</p>
          <LogTail lines={status.logTail ?? []} />
        </>
      ) : (
        <>
          <dl className="flex gap-6">
            {s.bestLapMs != null && (
              <div>
                <dt className="text-xs text-muted">{t("drive.bestLap")}</dt>
                <dd className="text-2xl font-semibold tabular-nums">{formatLapTime(s.bestLapMs)}</dd>
              </div>
            )}
            {s.position != null && <p className="self-end text-lg">{t("drive.position", { position: s.position, cars: s.cars })}</p>}
          </dl>
          <ol aria-label={t("drive.lapsList")} className="flex max-h-48 flex-col gap-1 overflow-auto text-sm tabular-nums">
            {s.laps.map((lap) => (
              <li key={lap.lap} className="flex justify-between gap-4">
                <span className="text-muted">{t("drive.lap", { n: lap.lap })}</span>
                <span>
                  {formatLapTime(lap.timeMs)}
                  {lap.cuts > 0 && <span className="ml-2 text-accent">{t("drive.cut")}</span>}
                </span>
              </li>
            ))}
          </ol>
        </>
      )}
    </div>
  );
}

export function SessionPanel({ setup }: { setup: DriveSetup }) {
  const { t } = useTranslation();
  const { data: status } = useGameStatus();
  const { data: cspJob } = useCspJobStatus();
  const { data: modStatus } = useModStatus();
  const launch = useLaunchGame();
  const clear = useClearGameStatus();
  const busy = isBusy(status) || launch.isPending || isCspJobBusy(cspJob) || isModBusy(modStatus);
  const ready = Boolean(setup.carId && setup.trackId);

  return (
    <section aria-label={t("drive.go")} className={card}>
      <button
        type="button"
        disabled={!ready || busy}
        onClick={() => launch.mutate(setup)}
        className="flex items-center justify-center gap-2 rounded-lg bg-accent py-4 text-xl font-semibold text-accent-text hover:opacity-90 disabled:opacity-40"
      >
        <Play size={22} aria-hidden />
        {t("drive.go")}
      </button>
      {launch.error && !busy && (
        <p role="alert" className="text-sm text-accent">
          {t("drive.launchFailed", { error: launch.error.message })}
        </p>
      )}
      {status?.phase === "starting" && <p role="status">{t("drive.starting")}</p>}
      {status?.phase === "running" && <p role="status">{t("drive.running")}</p>}
      {status?.phase === "failed" && (
        <div role="alert" className="flex flex-col gap-2">
          <p className="text-sm text-accent">{t("drive.launchFailed", { error: status.error ?? "" })}</p>
          <LogTail lines={status.logTail ?? []} />
          <button type="button" className={`${actionButton} self-start`} onClick={() => clear.mutate()}>
            {t("common.close")}
          </button>
        </div>
      )}
      {status?.phase === "finished" && <Results status={status} onDismiss={() => clear.mutate()} />}
    </section>
  );
}
