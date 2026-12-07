import { useTranslation } from "react-i18next";
import type { AssistLevel, AssistPreset, Assists, DriveSetup } from "../../lib/api";
import { assistPresets } from "../../lib/assists";
import { card, ChoiceGroup, SelectField, Slider, Toggle } from "./fields";

const PRESETS: AssistPreset[] = ["pro", "default", "easy", "custom"];
const LEVELS: AssistLevel[] = ["off", "factory", "on"];
type BoolKey = "idealLine" | "autoShifter" | "autoClutch" | "autoBlip" | "autoBrake" | "tyreBlankets" | "visualDamage";
type PercentKey = "stabilityControl" | "damage" | "fuelRate" | "tyreWear" | "slipstream";
const TOGGLES: BoolKey[] = ["idealLine", "autoShifter", "autoClutch", "autoBlip", "autoBrake", "tyreBlankets", "visualDamage"];
const SLIDERS: { key: PercentKey; max: number }[] = [
  { key: "stabilityControl", max: 100 },
  { key: "damage", max: 100 },
  { key: "fuelRate", max: 500 },
  { key: "tyreWear", max: 500 },
  { key: "slipstream", max: 500 },
];

interface Props {
  setup: DriveSetup;
  onChange: (change: (s: DriveSetup) => DriveSetup) => void;
}

export function AssistsCard({ setup, onChange }: Props) {
  const { t } = useTranslation();
  const a = setup.assists;
  const set = (patch: Partial<Assists>) => onChange((s) => ({ ...s, assists: { ...s.assists, ...patch } }));
  const levels = LEVELS.map((l) => ({ value: l, label: t(`drive.levels.${l}`) }));

  return (
    <section aria-labelledby="drive-assists" className={card}>
      <h2 id="drive-assists" className="text-sm font-semibold text-muted">
        {t("drive.assists")}
      </h2>
      <ChoiceGroup
        name="drive-assists-preset"
        legend={t("drive.assists")}
        value={setup.assistPreset}
        options={PRESETS.map((p) => ({ value: p, label: t(`drive.presets.${p}`) }))}
        onChange={(p) =>
          onChange((s) =>
            // Custom starts from whatever the previously active preset was giving.
            p === "custom" && s.assistPreset !== "custom"
              ? { ...s, assistPreset: p, assists: { ...assistPresets[s.assistPreset] } }
              : { ...s, assistPreset: p },
          )
        }
      />
      {setup.assistPreset === "custom" && (
        <div className="flex flex-col gap-3">
          <SelectField id="assist-abs" label={t("drive.abs")} value={a.abs} options={levels} onChange={(v) => set({ abs: v as AssistLevel })} />
          <SelectField
            id="assist-tc"
            label={t("drive.tractionControl")}
            value={a.tractionControl}
            options={levels}
            onChange={(v) => set({ tractionControl: v as AssistLevel })}
          />
          {SLIDERS.map(({ key, max }) => (
            <Slider
              key={key}
              id={`assist-${key}`}
              label={t(`drive.${key}`)}
              value={a[key]}
              min={0}
              max={max}
              step={5}
              display={t("drive.percent", { value: a[key] })}
              onChange={(v) => set({ [key]: v } as Partial<Assists>)}
            />
          ))}
          {TOGGLES.map((key) => (
            <Toggle key={key} id={`assist-${key}`} label={t(`drive.${key}`)} checked={a[key]} onChange={(v) => set({ [key]: v } as Partial<Assists>)} />
          ))}
        </div>
      )}
    </section>
  );
}
