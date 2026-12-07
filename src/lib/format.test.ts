import { describe, expect, it } from "vitest";
import { formatLapTime, formatTimeOfDay } from "./format";

describe("format", () => {
  it("formats lap times", () => {
    expect(formatLapTime(118500)).toBe("1:58.500");
    expect(formatLapTime(59007)).toBe("0:59.007");
    expect(formatLapTime(3723456)).toBe("62:03.456");
  });

  it("formats time of day", () => {
    expect(formatTimeOfDay(480)).toBe("08:00");
    expect(formatTimeOfDay(930)).toBe("15:30");
  });
});
