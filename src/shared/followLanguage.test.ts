import { describe, expect, it } from "vitest";
import { createFakeBridge } from "../bridge/fakeBridge";
import type { Bridge, Language, Settings } from "../bridge";
import { defaultSettings } from "../bridge/types";
import { followLanguage } from "./followLanguage";

/** Lets pending promise callbacks run. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("followLanguage", () => {
  it("applies the stored language, then every change", async () => {
    const fake = createFakeBridge("macos");
    const applied: Language[] = [];
    const stop = followLanguage(fake, (language) => applied.push(language));
    await settle();
    expect(applied).toEqual(["en"]);
    fake.controls.setLanguage("ko");
    fake.controls.setLanguage("system");
    expect(applied).toEqual(["en", "ko", "system"]);
    stop();
    fake.controls.setLanguage("en");
    expect(applied).toEqual(["en", "ko", "system"]);
  });

  it("ignores a bootstrap answer that arrives after a change", async () => {
    let answer: (settings: Settings) => void = () => {};
    let changed: (settings: Settings) => void = () => {};
    const bridge: Pick<Bridge, "getBootstrap" | "onSettingsChanged"> = {
      getBootstrap: () =>
        new Promise((resolve) => {
          answer = (settings) =>
            resolve({
              settings,
              platform: "macos",
              unavailableShortcuts: [],
              settingsUnreadable: false,
              windowManagers: [],
              scriptFolder: "/s",
              defaultScriptFolder: "/s",
              scriptFolderShared: false,
              scriptsLeftOut: [],
              scriptsLeftOutTotal: 0,
              droppedQuicklinks: 0,
            });
        }),
      onSettingsChanged: async (listener) => {
        changed = listener;
        return () => {};
      },
    };
    const applied: Language[] = [];
    followLanguage(bridge, (language) => applied.push(language));
    await settle();
    changed({ ...defaultSettings("macos"), language: "ko" });
    answer(defaultSettings("macos"));
    await settle();
    expect(applied).toEqual(["ko"]);
  });
});
