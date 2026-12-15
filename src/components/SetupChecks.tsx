import { CircleAlert, CircleCheck, LoaderCircle, type LucideIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useCspInfo } from "../lib/csp";
import { useEnvCheck, useScanStatus } from "../lib/library";

type Tone = "ok" | "warn" | "pending";

interface Row {
  id: string;
  label: string;
  tone: Tone;
  text: string;
}

const ICONS: Record<Tone, { Icon: LucideIcon; className: string }> = {
  ok: { Icon: CircleCheck, className: "text-accent" },
  warn: { Icon: CircleAlert, className: "text-muted" },
  pending: { Icon: LoaderCircle, className: "animate-spin text-muted" },
};

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * First-run environment overview: Steam, Visual C++ runtime, Custom Shaders Patch and the initial library
 * index. It is advisory only - nothing here blocks the Continue button.
 */
export function SetupChecks() {
  const { t } = useTranslation();
  const env = useEnvCheck();
  const csp = useCspInfo();
  const scan = useScanStatus();

  const rows: Row[] = [];

  const checking = { tone: "pending", text: t("gameFolder.env.checking") } as const;
  if (env.isError) {
    const failed = { tone: "warn", text: t("gameFolder.env.failed", { error: message(env.error) }) } as const;
    rows.push({ id: "steam", label: t("gameFolder.env.steam.label"), ...failed });
    rows.push({ id: "vcRedist", label: t("gameFolder.env.vcRedist.label"), ...failed });
  } else {
    rows.push({
      id: "steam",
      label: t("gameFolder.env.steam.label"),
      ...(env.data
        ? env.data.steam
          ? { tone: "ok", text: t("gameFolder.env.steam.ok") }
          : { tone: "warn", text: t("gameFolder.env.steam.missing") }
        : checking),
    } as Row);
    rows.push({
      id: "vcRedist",
      label: t("gameFolder.env.vcRedist.label"),
      ...(env.data
        ? env.data.vcRedist
          ? { tone: "ok", text: t("gameFolder.env.vcRedist.ok") }
          : { tone: "warn", text: t("gameFolder.env.vcRedist.missing") }
        : checking),
    } as Row);
  }

  const cspLabel = t("gameFolder.env.csp.label");
  if (csp.isError) {
    rows.push({ id: "csp", label: cspLabel, tone: "warn", text: t("gameFolder.env.failed", { error: message(csp.error) }) });
  } else if (!csp.data) {
    rows.push({ id: "csp", label: cspLabel, ...checking });
  } else if (!csp.data.installed) {
    rows.push({ id: "csp", label: cspLabel, tone: "warn", text: t("gameFolder.env.csp.missing") });
  } else if (!csp.data.enabled) {
    rows.push({ id: "csp", label: cspLabel, tone: "warn", text: t("gameFolder.env.csp.disabled") });
  } else {
    rows.push({
      id: "csp",
      label: cspLabel,
      tone: "ok",
      text: csp.data.version
        ? t("gameFolder.env.csp.ok", { version: csp.data.version })
        : t("gameFolder.env.csp.okNoVersion"),
    });
  }

  const indexLabel = t("gameFolder.env.index.label");
  const status = scan.data;
  if (scan.isError || status?.error) {
    rows.push({
      id: "index",
      label: indexLabel,
      tone: "warn",
      text: t("gameFolder.env.index.failed", { error: status?.error ?? message(scan.error) }),
    });
  } else if (!status) {
    rows.push({ id: "index", label: indexLabel, tone: "pending", text: t("gameFolder.env.index.starting") });
  } else if (status.running) {
    rows.push({
      id: "index",
      label: indexLabel,
      tone: "pending",
      text: status.total > 0
        ? t("gameFolder.env.index.running", { done: status.done, total: status.total })
        : t("gameFolder.env.index.starting"),
    });
  } else {
    rows.push({
      id: "index",
      label: indexLabel,
      tone: "ok",
      text: t("gameFolder.env.index.done", { cars: status.cars, tracks: status.tracks }),
    });
  }

  return (
    <section aria-labelledby="setup-env-title" className="flex flex-col gap-2">
      <div className="flex flex-col gap-0.5">
        <h2 id="setup-env-title" className="text-sm font-semibold">
          {t("gameFolder.env.title")}
        </h2>
        <p className="text-xs text-muted">{t("gameFolder.env.hint")}</p>
      </div>
      <ul className="flex flex-col divide-y divide-line rounded-lg border border-line bg-bg/60">
        {rows.map(({ id, label, tone, text }) => {
          const { Icon, className } = ICONS[tone];
          return (
            <li key={id} data-testid={`env-${id}`} data-tone={tone} className="flex items-start gap-2.5 px-3 py-2">
              <Icon size={16} className={`mt-0.5 shrink-0 ${className}`} aria-hidden />
              <div className="flex min-w-0 flex-col">
                <span className="text-sm font-medium">{label}</span>
                <span className="text-xs text-muted">{text}</span>
              </div>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
