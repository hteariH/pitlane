import type { AssistPreset, Assists } from "./api";

const defaultAssists: Assists = {
  idealLine: false,
  autoBlip: true,
  stabilityControl: 0,
  autoBrake: false,
  autoShifter: false,
  abs: "factory",
  tractionControl: "factory",
  autoClutch: true,
  visualDamage: true,
  damage: 50,
  fuelRate: 100,
  tyreWear: 100,
  tyreBlankets: true,
  slipstream: 100,
};

/** Mirrors `Assists::preset` in src-tauri/src/drive.rs; `custom` starts from Default there too. */
export const assistPresets: Record<AssistPreset, Assists> = {
  default: defaultAssists,
  custom: defaultAssists,
  pro: { ...defaultAssists, autoBlip: false, autoClutch: false, damage: 100 },
  easy: {
    ...defaultAssists,
    idealLine: true,
    stabilityControl: 50,
    autoShifter: true,
    abs: "on",
    tractionControl: "on",
    damage: 0,
    fuelRate: 0,
    tyreWear: 0,
  },
};
