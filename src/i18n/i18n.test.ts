import { describe, expect, it } from "vitest";
import en from "./en.json";
import uk from "./uk.json";
import { detectLanguage, resolveLanguage } from "./index";

function keys(obj: object, prefix = ""): string[] {
  return Object.entries(obj).flatMap(([k, v]) =>
    typeof v === "object" && v !== null ? keys(v, `${prefix}${k}.`) : [`${prefix}${k}`],
  );
}

describe("detectLanguage", () => {
  it("picks Ukrainian for uk and uk-UA", () => {
    expect(detectLanguage(["uk"])).toBe("uk");
    expect(detectLanguage(["uk-UA", "en-US"])).toBe("uk");
  });

  it("picks the first supported language in order", () => {
    expect(detectLanguage(["de-DE", "en-GB", "uk"])).toBe("en");
  });

  it("falls back to English, including for Russian", () => {
    expect(detectLanguage(["ru-RU"])).toBe("en");
    expect(detectLanguage([])).toBe("en");
  });
});

describe("resolveLanguage", () => {
  it("prefers the saved choice over the OS", () => {
    expect(resolveLanguage("en", ["uk-UA"])).toBe("en");
  });

  it("uses the OS when no choice is saved", () => {
    expect(resolveLanguage(null, ["uk-UA"])).toBe("uk");
  });
});

describe("catalogues", () => {
  it("en and uk define exactly the same keys", () => {
    expect(keys(uk).sort()).toEqual(keys(en).sort());
  });
});
