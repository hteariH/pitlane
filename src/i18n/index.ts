import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import type { Language } from "../bindings";
import en from "./en.json";
import uk from "./uk.json";

const SUPPORTED: readonly Language[] = ["en", "uk"];

export function detectLanguage(langs: readonly string[]): Language {
  for (const tag of langs) {
    const base = tag.toLowerCase().split("-")[0] as Language;
    if (SUPPORTED.includes(base)) return base;
  }
  return "en";
}

export function resolveLanguage(pref: Language | null, langs: readonly string[]): Language {
  return pref ?? detectLanguage(langs);
}

export function initI18n(lng: Language) {
  if (!i18n.isInitialized) {
    void i18n.use(initReactI18next).init({
      resources: { en: { translation: en }, uk: { translation: uk } },
      lng,
      fallbackLng: "en",
      interpolation: { escapeValue: false },
      initAsync: false,
    });
  } else {
    void i18n.changeLanguage(lng);
  }
  return i18n;
}
