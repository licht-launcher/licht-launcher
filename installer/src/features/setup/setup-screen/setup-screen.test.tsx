import { SetupScreen } from "@installer/features/setup/setup-screen";
import type { InstallerState } from "@installer/lib/generated/InstallerState";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { getInstallerState, installLauncher, launchLauncher } = vi.hoisted(
  () => ({
    getInstallerState: vi.fn(),
    installLauncher: vi.fn(),
    launchLauncher: vi.fn(),
  }),
);

vi.mock("@installer/api/commands", () => ({
  getInstallerState,
  installLauncher,
  launchLauncher,
}));

const fresh: InstallerState = {
  version: "0.4.0",
  bundled: true,
  defaultDirectory: "C:\\Users\\Ana\\AppData\\Local\\Licht Launcher",
  installed: null,
};

function renderScreen() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  render(
    <QueryClientProvider client={client}>
      <SetupScreen />
    </QueryClientProvider>,
  );
}

describe("SetupScreen", () => {
  beforeEach(() => {
    getInstallerState.mockReset();
    installLauncher.mockReset();
    launchLauncher.mockReset();
  });

  it("waits for the installation to be read", () => {
    getInstallerState.mockReturnValue(new Promise(() => {}));

    renderScreen();

    expect(screen.getByRole("status", { name: "Loading" })).toBeInTheDocument();
  });

  it("says when the installation cannot be read", async () => {
    getInstallerState.mockRejectedValue("access denied");

    renderScreen();

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Could not read this computer's installation: access denied",
    );
  });

  it("explains a build without the launcher inside", async () => {
    getInstallerState.mockResolvedValue({ ...fresh, bundled: false });

    renderScreen();

    expect(
      await screen.findByRole("status", { name: "Nothing to install" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Install" }),
    ).not.toBeInTheDocument();
  });

  it("installs into the folder the user chose, then opens the launcher", async () => {
    getInstallerState.mockResolvedValue(fresh);
    installLauncher.mockResolvedValue(undefined);
    launchLauncher.mockResolvedValue(undefined);

    renderScreen();

    const folder = await screen.findByLabelText("Install folder");
    expect(folder).toHaveValue(fresh.defaultDirectory);
    fireEvent.change(folder, { target: { value: "D:\\Games\\Licht" } });
    fireEvent.click(screen.getByRole("button", { name: "Install" }));

    fireEvent.click(
      await screen.findByRole("button", { name: "Open Licht Launcher" }),
    );
    expect(installLauncher).toHaveBeenCalledWith("D:\\Games\\Licht");
    await waitFor(() => expect(launchLauncher).toHaveBeenCalledTimes(1));
  });

  it("updates in the installed folder and shows why a failed setup stopped", async () => {
    getInstallerState.mockResolvedValue({
      ...fresh,
      installed: { version: "0.3.1", directory: "D:\\Licht" },
    });
    installLauncher.mockRejectedValue("The setup failed with code 2.");

    renderScreen();

    expect(
      await screen.findByText("Version 0.3.1 is installed in D:\\Licht."),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Install folder")).toHaveValue("D:\\Licht");
    fireEvent.click(screen.getByRole("button", { name: "Update" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The setup failed with code 2.",
    );
    expect(screen.getByRole("button", { name: "Update" })).toBeEnabled();
  });

  it("does not install into an empty folder", async () => {
    getInstallerState.mockResolvedValue(fresh);

    renderScreen();

    fireEvent.change(await screen.findByLabelText("Install folder"), {
      target: { value: "  " },
    });

    expect(screen.getByRole("button", { name: "Install" })).toBeDisabled();
  });
});
