import { ArrowRight, ShieldCheck } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { Language, Settings, Theme } from "../bindings";
import { useAcRootCheck } from "../lib/library";
import { useSettings, useUpdateSettings } from "../lib/settings";
import { GameFolderPicker } from "./GameFolderPicker";
import { SetupChecks } from "./SetupChecks";

const select =
  "rounded-md border border-line bg-bg px-2.5 py-1.5 text-sm text-text outline-none focus:border-accent";

export function GameFolderSetup() {
  const { t } = useTranslation();
  const { data: settings } = useSettings();
  const updateSettings = useUpdateSettings();
  const check = useAcRootCheck(settings?.acRoot ?? null);
  const [error, setError] = useState<string | null>(null);
  const [finishing, setFinishing] = useState(false);
  const ready = check.data === "ok";

  const fail = (e: unknown) => setError(e instanceof Error ? e.message : String(e));

  // Patches go on top of the latest cached settings, so a folder saved by the picker at the same
  // moment is not overwritten with this render's snapshot.
  const change = (patch: Partial<Settings>) => {
    setError(null);
    updateSettings(patch).catch(fail);
  };

  const finish = () => {
    if (finishing) return;
    setFinishing(true);
    setError(null);
    updateSettings({ onboardingCompleted: true })
      .catch(fail)
      .finally(() => setFinishing(false));
  };

  return (
    <section className="mx-auto mt-10 flex max-w-xl flex-col gap-5 rounded-xl border border-line bg-panel p-6">
      <div className="flex flex-col gap-1.5">
        <p className="text-xs font-semibold uppercase tracking-wider text-accent">
          {t("gameFolder.setupWelcome")}
        </p>
        <h1 className="text-xl font-semibold">{t("gameFolder.setupTitle")}</h1>
        <p className="text-sm text-muted">{t("gameFolder.setupText")}</p>
      </div>

      {settings && (
        <div className="grid grid-cols-2 gap-3 rounded-lg border border-line bg-bg/60 p-3">
          <label className="flex flex-col gap-1 text-xs text-muted">
            {t("settings.language")}
            <select
              aria-label={t("settings.language")}
              className={select}
              value={settings.language ?? "auto"}
              onChange={(e) =>
                change({ language: e.target.value === "auto" ? null : (e.target.value as Language) })
              }
            >
              <option value="auto">{t("settings.languageAuto")}</option>
              <option value="en">English</option>
              <option value="uk">Українська</option>
            </select>
          </label>
          <label className="flex flex-col gap-1 text-xs text-muted">
            {t("settings.theme")}
            <select
              aria-label={t("settings.theme")}
              className={select}
              value={settings.theme}
              onChange={(e) => change({ theme: e.target.value as Theme })}
            >
              <option value="dark">{t("settings.themeDark")}</option>
              <option value="light">{t("settings.themeLight")}</option>
            </select>
          </label>
        </div>
      )}

      <GameFolderPicker />

      {ready && <SetupChecks />}

      <div className="flex flex-col items-end gap-2">
        <button
          type="button"
          disabled={!ready || finishing}
          onClick={finish}
          className="inline-flex items-center gap-2 rounded-md bg-accent px-4 py-2 text-sm font-medium text-white hover:opacity-90 disabled:opacity-50"
        >
          {t("gameFolder.setupContinue")}
          <ArrowRight size={16} aria-hidden />
        </button>
        {error && (
          <p role="alert" className="text-sm text-accent">
            {t("gameFolder.error", { error })}
          </p>
        )}
      </div>

      <div className="flex items-start gap-2 rounded-lg border border-line bg-bg/60 px-3 py-2.5 text-xs text-muted">
        <ShieldCheck size={15} className="mt-0.5 shrink-0 text-accent" aria-hidden />
        <p>{t("gameFolder.setupSafety")}</p>
      </div>
    </section>
  );
}
