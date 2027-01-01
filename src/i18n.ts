import de from "./locales/de.json";
import en from "./locales/en.json";
import ru from "./locales/ru.json";
import tr from "./locales/tr.json";

export const locales = { tr, en, de, ru } as const;
export type Lang = keyof typeof locales;
export type Key = keyof typeof en;

export const languageNames: Record<Lang, string> = { tr: "Türkçe", en: "English", de: "Deutsch", ru: "Русский" };

export function pickLanguage(saved: string | null | undefined, system: readonly string[]): Lang {
  for (const candidate of [saved, ...system]) {
    const code = candidate?.slice(0, 2).toLowerCase();
    if (code && code in locales) return code as Lang;
  }
  return "en";
}

export type Translate = (key: Key, vars?: Record<string, string | number>) => string;

export const translator =
  (lang: Lang): Translate =>
  (key, vars) =>
    (locales[lang][key] ?? en[key] ?? key).replace(/\{(\w+)\}/g, (whole, name) => String(vars?.[name] ?? whole));
