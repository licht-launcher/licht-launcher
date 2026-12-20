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

  it("reinstalls the same version", () => {
    expect(
      installAction({
        ...state,
        installed: { version: "0.4.0", directory: state.defaultDirectory },
      }),
    ).toBe("Reinstall");
  });
});
