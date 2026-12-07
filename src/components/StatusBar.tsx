import { useTranslation } from "react-i18next";
import { formatMegabytes, useCspJobStatus } from "../lib/csp";
import { useScanStatus } from "../lib/library";
import { useModStatus } from "../lib/mods";
import { useOnlineStatus } from "../lib/online";

export function StatusBar() {
  const { t } = useTranslation();
  const { data: scan } = useScanStatus();
  const { data: mod } = useModStatus();
  const { data: cspJob } = useCspJobStatus();
  const { data: online } = useOnlineStatus();

  let text = t("status.ready");
  let tone = "text-muted";
  if (cspJob?.phase === "downloading") {
    text =
      cspJob.totalKb > 0
        ? t("status.cspDownloading", {
            version: cspJob.version ?? "",
            done: formatMegabytes(cspJob.downloadedKb),
            total: formatMegabytes(cspJob.totalKb),
          })
        : t("status.cspDownloadingUnknown", {
            version: cspJob.version ?? "",
            done: formatMegabytes(cspJob.downloadedKb),
          });
  } else if (cspJob?.phase === "installing") {
    text = t("status.cspInstalling", { version: cspJob.version ?? "" });
  } else if (cspJob?.phase === "failed" && cspJob.error) {
    text = t("status.cspFailed", { error: cspJob.error });
    tone = "text-accent";
  } else if (mod?.phase === "unpacking") {
    text = mod.total > 0 ? t("status.unpacking", { done: mod.done, total: mod.total }) : t("status.unpackingStart");
  } else if (mod?.phase === "installing") {
    text = t("status.installing", { done: mod.done, total: mod.total });
  } else if (scan?.running) {
    text = t("status.scanning", { done: scan.done, total: scan.total });
  } else if (scan?.error) {
    text = t("status.scanFailed", { error: scan.error });
    tone = "text-accent";
  } else if (online?.loading) {
    text = t("status.onlineLoading");
  } else if (online?.pinging) {
    text = t("status.onlinePinging", { done: online.pinged, total: online.total });
  } else if (scan && scan.cars + scan.tracks > 0) {
    text = t("status.indexed", { cars: scan.cars, tracks: scan.tracks });
  }

  return (
    <footer className={`flex h-7 shrink-0 items-center border-t border-line bg-panel px-3 text-xs ${tone}`}>
      {text}
    </footer>
  );
}
