import { afterEach, describe, expect, it } from "vitest";
import { en } from "./en";
import {
  currentLocale,
  localeFor,
  resolveLocale,
  setLanguage,
  subscribeLocale,
  t,
  translate,
} from "./index";
import { ko } from "./ko";

describe("i18n", () => {
  it("follows the first Korean or English system language", () => {
    expect(resolveLocale(["ko-KR", "en-US"])).toBe("ko");
    expect(resolveLocale(["fr-FR", "en-GB", "ko"])).toBe("en");
    expect(resolveLocale(["ja-JP"])).toBe("en");
    expect(resolveLocale([])).toBe("en");
  });

  it("counts only whole language codes", () => {
    // Konkani and Kosraean are not Korean; Enets is not English.
    expect(resolveLocale(["kok-IN", "ko-KR"])).toBe("ko");
    expect(resolveLocale(["kos", "en"])).toBe("en");
    expect(resolveLocale(["enf", "ko"])).toBe("ko");
    expect(resolveLocale(["kok"])).toBe("en");
    expect(resolveLocale(["ko_KR"])).toBe("ko");
    expect(resolveLocale(["KO"])).toBe("ko");
  });

  it("fills placeholders and leaves unknown ones visible", () => {
    expect(
      translate("en", "settings.shortcut.clear", { name: "Open ratelpaw" }),
    ).toBe("Disable Open ratelpaw");
    expect(translate("ko", "settings.shortcut.clear")).toBe("{name} 끄기");
  });

  it("has the same keys and placeholders in both languages", () => {
    expect(Object.keys(ko).sort()).toEqual(Object.keys(en).sort());
    const placeholders = (text: string) =>
      [...text.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort();
    for (const key of Object.keys(en) as (keyof typeof en)[]) {
      expect(placeholders(ko[key]), key).toEqual(placeholders(en[key]));
    }
  });

  it("explains how to turn off Spotlight's shortcut in both languages", () => {
    expect(en["settings.shortcut.spotlight"]).toContain(
      "System Settings › Keyboard › Keyboard Shortcuts › Spotlight",
    );
    expect(ko["settings.shortcut.spotlight"]).toContain(
      "시스템 설정 › 키보드 › 키보드 단축키 › Spotlight",
    );
  });
});

describe("the chosen language", () => {
  afterEach(() => setLanguage("en"));

  it("starts in English, the setting's default", () => {
    expect(currentLocale()).toBe("en");
    expect(t("settings.general")).toBe("General");
  });

  it("follows the system only when asked to", () => {
    expect(localeFor("system", ["ko-KR", "en-US"])).toBe("ko");
    expect(localeFor("system", ["ja-JP"])).toBe("en");
    expect(localeFor("en", ["ko-KR"])).toBe("en");
    expect(localeFor("ko", ["en-US"])).toBe("ko");
  });

  it("switches the text at once and tells subscribers once per change", () => {
    let calls = 0;
    const stop = subscribeLocale(() => {
      calls += 1;
    });
    setLanguage("ko");
    expect(currentLocale()).toBe("ko");
    expect(t("settings.general")).toBe("일반");
    setLanguage("ko");
    expect(calls).toBe(1);
    setLanguage("en");
    expect(t("settings.general")).toBe("General");
    expect(calls).toBe(2);
    stop();
    setLanguage("ko");
    expect(calls).toBe(2);
  });
});
