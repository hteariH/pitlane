import { useTranslation } from "react-i18next";
import type { Conditions, DriveMode, DriveSetup, GripPreset, RaceOptions } from "../../lib/api";
import { useWeathers } from "../../lib/drive";
import { formatTimeOfDay } from "../../lib/format";
import { card, ChoiceGroup, NumberField, SelectField, Slider } from "./fields";

const MODES: DriveMode[] = ["practice", "hotlap", "race", "trackDay", "drift"];
const GRIPS: GripPreset[] = ["dusty", "old", "slow", "green", "fast", "optimum"];
const MAX_OPPONENTS = 31;

interface Props {
  setup: DriveSetup;
  onChange: (change: (s: DriveSetup) => DriveSetup) => void;
}

export function ConditionsCard({ setup, onChange }: Props) {
  const { t } = useTranslation();
  const { data: weathers = [] } = useWeathers();
  const { mode, conditions: c, race: r } = setup;
  const setCond = (patch: Partial<Conditions>) => onChange((s) => ({ ...s, conditions: { ...s.conditions, ...patch } }));
  const setRace = (patch: Partial<RaceOptions>) => onChange((s) => ({ ...s, race: { ...s.race, ...patch } }));
  const weatherOptions = weathers.map((w) => ({ value: w.id, label: w.name }));
  if (!weatherOptions.some((o) => o.value === c.weather)) weatherOptions.push({ value: c.weather, label: c.weather });
  const timed = mode === "practice" || mode === "hotlap" || mode === "drift";
  const withOpponents = mode === "race" || mode === "trackDay";

  return (
    <section aria-labelledby="drive-conditions" className={card}>
      <h2 id="drive-conditions" className="text-sm font-semibold text-muted">
        {t("drive.conditions")}
      </h2>
      <ChoiceGroup
        name="drive-mode"
        legend={t("drive.mode")}
        value={mode}
        options={MODES.map((m) => ({ value: m, label: t(`drive.modes.${m}`) }))}
        onChange={(m) => onChange((s) => ({ ...s, mode: m }))}
      />
      {timed && (
        <NumberField
          id="drive-duration"
          label={t("drive.duration")}
          value={setup.durationMinutes}
          min={1}
          max={720}
          onChange={(v) => onChange((s) => ({ ...s, durationMinutes: v }))}
        />
      )}
      {mode === "race" && <NumberField id="drive-laps" label={t("drive.laps")} value={r.laps} min={1} max={999} onChange={(v) => setRace({ laps: v })} />}
      {withOpponents && (
        <>
          <NumberField
            id="drive-opponents"
            label={t("drive.opponents")}
            value={r.opponents}
            min={0}
            max={MAX_OPPONENTS}
            onChange={(v) =>
              onChange((s) => ({ ...s, race: { ...s.race, opponents: v, gridPosition: Math.min(s.race.gridPosition, v + 1) } }))
            }
          />
          <Slider
            id="drive-ai-level"
            label={t("drive.aiLevel")}
            value={r.aiLevel}
            min={70}
            max={100}
            display={t("drive.percent", { value: r.aiLevel })}
            onChange={(v) => setRace({ aiLevel: v })}
          />
        </>
      )}
      {mode === "race" && (
        <NumberField
          id="drive-grid"
          label={t("drive.gridPosition")}
          value={r.gridPosition}
          min={1}
          max={r.opponents + 1}
          onChange={(v) => setRace({ gridPosition: v })}
        />
      )}
      <Slider
        id="drive-time"
        label={t("drive.time")}
        value={c.timeMinutes}
        min={480}
        max={1080}
        step={15}
        display={formatTimeOfDay(c.timeMinutes)}
        onChange={(v) => setCond({ timeMinutes: v })}
      />
      <Slider
        id="drive-temperature"
        label={t("drive.temperature")}
        value={c.ambientTemp}
        min={0}
        max={36}
        display={t("drive.temperatureValue", { value: c.ambientTemp })}
        onChange={(v) => setCond({ ambientTemp: v })}
      />
      <SelectField id="drive-weather" label={t("drive.weather")} value={c.weather} options={weatherOptions} onChange={(v) => setCond({ weather: v })} />
      <SelectField
        id="drive-grip"
        label={t("drive.grip")}
        value={c.grip}
        options={GRIPS.map((g) => ({ value: g, label: t(`drive.grips.${g}`) }))}
        onChange={(v) => setCond({ grip: v as GripPreset })}
      />
    </section>
  );
}
