import { describe, expect, it } from "vitest";
import cargoToml from "../../src-tauri/Cargo.toml?raw";
import tauriConfig from "../../src-tauri/tauri.conf.json";
import packageJson from "../../package.json";

describe("app version", () => {
  // The settings window shows package.json's version; the bundle and the
  // core carry their own copies.
  it("is the same in package.json, tauri.conf.json and Cargo.toml", () => {
    const cargo = /^version = "([^"]+)"$/m.exec(cargoToml);
    expect(tauriConfig.version).toBe(packageJson.version);
    expect(cargo?.[1]).toBe(packageJson.version);
  });
});
