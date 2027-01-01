import { describe, expect, it } from "vitest";
import { bytes, diffLines, fillPrompt, fit, readPrompts } from "./format";
import { locales, pickLanguage, translator } from "./i18n";

const placeholders = (s: string) => (s.match(/\{\w+\}/g) ?? []).sort();

describe("translations", () => {
  it("every language has the same keys and placeholders", () => {
    const keys = Object.keys(locales.en).sort();
    for (const [lang, table] of Object.entries(locales)) {
      expect(Object.keys(table).sort(), lang).toEqual(keys);
      for (const key of keys as (keyof typeof locales.en)[]) {
        expect(placeholders(table[key]), `${lang} ${key}`).toEqual(placeholders(locales.en[key]));
        expect(table[key].trim(), `${lang} ${key}`).not.toBe("");
      }
    }
  });

  it("picks the saved language, then the system one, then English", () => {
    expect(pickLanguage("de", ["tr-TR"])).toBe("de");
    expect(pickLanguage(null, ["fr-FR", "ru-RU"])).toBe("ru");
    expect(pickLanguage(null, ["ja"])).toBe("en");
    expect(translator("tr")("quota.used", { n: 40 })).toBe("%40 kullanıldı");
  });
});

describe("formatting", () => {
  it("sizes and model fit", () => {
    expect(bytes(5 * 1024 ** 3)).toBe("5.0 GB");
    expect(fit(4e9, 8e9, 16e9)).toBe("gpu");
    expect(fit(9e9, 8e9, 16e9)).toBe("ram");
    expect(fit(40e9, null, 16e9)).toBe("none");
  });

  it("fills prompt fields from the last analysis", () => {
    const values = { file: "C:\\a.bin", hash: "ab", report: "R" };
    expect(fillPrompt("{dosya} {hash} {report} {other}", values)).toBe("C:\\a.bin ab R {other}");
    expect(fillPrompt("{file}", null)).toBe("{file}");
  });

  it("reads the user's prompt files", () => {
    expect(readPrompts("notes.md", "\uFEFF  Explain {file}\n")).toEqual([{ title: "notes", text: "Explain {file}" }]);
    expect(readPrompts("empty.txt", "  ")).toEqual([]);
    const json = JSON.stringify([{ title: "A", text: "one" }, { name: "B", prompt: "two" }, "three", { title: "no text" }, null]);
    expect(readPrompts("set.JSON", json)).toEqual([{ title: "A", text: "one" }, { title: "B", text: "two" }, { title: "set 3", text: "three" }]);
    expect(() => readPrompts("bad.json", "{")).toThrow();
  });

  it("diffs added and removed lines", () => {
    const diff = diffLines("a\nb\nc", "a\nx\nc");
    expect(diff.map((l) => l.kind + l.text)).toEqual([" a", "-b", "+x", " c"]);
    expect(diffLines("", "n").map((l) => l.kind)).toEqual(["+"]);
  });
});
