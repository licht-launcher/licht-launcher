import { installAction } from "@installer/features/setup/lib/install-action";
import type { InstallerState } from "@installer/lib/generated/InstallerState";
import { describe, expect, it } from "vitest";

const state: InstallerState = {
  version: "0.4.0",
  bundled: true,
  defaultDirectory: "C:\\Users\\Ana\\AppData\\Local\\Licht Launcher",
  installed: null,
};

describe("installAction", () => {
  it("installs when the launcher is not there yet", () => {
    expect(installAction(state)).toBe("Install");
  });

  it("updates an older launcher", () => {
    expect(
      installAction({
        ...state,
        installed: { version: "0.3.1", directory: state.defaultDirectory },
      }),
    ).toBe("Update");
  });

  it("compares versions by number, not as text", () => {
    expect(
      installAction({
        ...state,
        version: "0.10.0",
        installed: { version: "0.9.2", directory: state.defaultDirectory },
      }),
    ).toBe("Update");
  });

  it("says so when the installed launcher is newer", () => {
    expect(
      installAction({
        ...state,
        installed: { version: "0.5.0", directory: state.defaultDirectory },
      }),
    ).toBe("Downgrade");
  });

  it("updates over a version it cannot read", () => {
    expect(
      installAction({
        ...state,
        installed: { version: "unknown", directory: state.defaultDirectory },
      }),
    ).toBe("Update");
  });

  it("reinstalls the same version", () => {
    expect(
      installAction({
        ...state,
        installed: { version: "0.4.0", directory: state.defaultDirectory },
      }),
    ).toBe("Reinstall");
  });
});
