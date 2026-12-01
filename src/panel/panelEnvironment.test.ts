import { describe, expect, it } from "vitest";
import { createFakeBridge } from "../bridge/fakeBridge";
import { panelEnvironment } from "./panelEnvironment";

describe("panel environment", () => {
  it("shows the clipboard shortcut as keycaps for the platform", async () => {
    const mac = await createFakeBridge("macos").getBootstrap();
    const windows = await createFakeBridge("windows").getBootstrap();
    expect(panelEnvironment(mac).clipboardShortcut).toBe("⌘⇧C");
    expect(panelEnvironment(windows)).toEqual({
      platform: "windows",
      clipboardShortcut: "Alt+Shift+V",
    });
  });

  it("leaves out a clipboard shortcut that is disabled or refused", async () => {
    const refused = await createFakeBridge("macos", {
      unavailable: ["clipboardHistory"],
    }).getBootstrap();
    expect(panelEnvironment(refused).clipboardShortcut).toBeNull();

    const bootstrap = await createFakeBridge("macos").getBootstrap();
    const disabled = {
      ...bootstrap,
      settings: {
        ...bootstrap.settings,
        shortcuts: { ...bootstrap.settings.shortcuts, clipboardHistory: "" },
      },
    };
    expect(panelEnvironment(disabled).clipboardShortcut).toBeNull();
  });
});
