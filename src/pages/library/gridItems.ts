import type { CarSummary, TrackSummary } from "../../lib/api";
import { trackKey } from "../../lib/library";
import type { GridItem } from "./ContentGrid";

export const carItems = (cars: CarSummary[]): GridItem[] =>
  cars.map((c) => ({ key: c.id, name: c.name, subtitle: c.brand, thumb: c.thumb, favourite: c.favourite, hasProblem: c.hasProblem }));

export const trackItems = (tracks: TrackSummary[]): GridItem[] =>
  tracks.map((t) => ({
    key: trackKey(t.id, t.layout),
    name: t.name,
    subtitle: t.country,
    thumb: t.thumb,
    favourite: t.favourite,
    hasProblem: t.hasProblem,
  }));
