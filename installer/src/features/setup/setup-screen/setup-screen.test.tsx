import { SetupScreen } from "@installer/features/setup/setup-screen";
import type { InstallerState } from "@installer/lib/generated/InstallerState";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const commands = vi.hoisted(() => ({
  getInstallerState: vi.fn(),
  installLauncher: vi.fn(),
  launchLauncher: vi.fn(),
  openDocument: vi.fn(),
}));
const windowApi = vi.hoisted(() => ({
  chooseFolder: vi.fn(),
  minimizeWindow: vi.fn(),
  closeWindow: vi.fn(),
}));

vi.mock("@installer/api/commands", () => commands);
vi.mock("@installer/api/window", () => windowApi);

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
    for (const mock of [
      ...Object.values(commands),
      ...Object.values(windowApi),
    ]) {
      mock.mockReset();
    }
    windowApi.closeWindow.mockResolvedValue(undefined);
  });

  it("waits for the installation to be read", () => {
    commands.getInstallerState.mockReturnValue(new Promise(() => {}));

    renderScreen();

    expect(screen.getByRole("status", { name: "Loading" })).toBeInTheDocument();
  });

  it("says when the installation cannot be read", async () => {
    commands.getInstallerState.mockRejectedValue("access denied");

    renderScreen();

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Could not read this computer's installation: access denied",
    );
  });

  it("explains a build without the launcher inside", async () => {
    commands.getInstallerState.mockResolvedValue({ ...fresh, bundled: false });

    renderScreen();

    expect(
      await screen.findByRole("status", { name: "Nothing to install" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Install" }),
    ).not.toBeInTheDocument();
  });

  it("installs with the defaults in one click, then opens the launcher", async () => {
    commands.getInstallerState.mockResolvedValue(fresh);
    commands.installLauncher.mockResolvedValue(undefined);
    commands.launchLauncher.mockResolvedValue(undefined);

    renderScreen();

    fireEvent.click(await screen.findByRole("button", { name: "Install" }));

    fireEvent.click(
      await screen.findByRole("button", { name: "Open Licht Launcher" }),
    );
    expect(commands.installLauncher).toHaveBeenCalledWith({
      directory: fresh.defaultDirectory,
      shortcuts: true,
    });
    await waitFor(() =>
      expect(commands.launchLauncher).toHaveBeenCalledTimes(1),
    );
  });

  it("updates in the installed folder", async () => {
    commands.getInstallerState.mockResolvedValue({
      ...fresh,
      installed: { version: "0.3.1", directory: "D:\\Licht" },
    });
    commands.installLauncher.mockResolvedValue(undefined);

    renderScreen();

    fireEvent.click(await screen.findByRole("button", { name: "Update" }));

    await screen.findByRole("region", { name: "Installed" });
    expect(commands.installLauncher).toHaveBeenCalledWith({
      directory: "D:\\Licht",
      shortcuts: true,
    });
  });

  it("installs with the customized options", async () => {
    commands.getInstallerState.mockResolvedValue(fresh);
    commands.installLauncher.mockResolvedValue(undefined);

    renderScreen();

    fireEvent.click(
      await screen.findByRole("button", { name: "Customize installation" }),
    );
    fireEvent.change(screen.getByLabelText("Install folder"), {
      target: { value: "D:\\Games\\Licht" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    fireEvent.click(screen.getByRole("switch", { name: "Create shortcuts" }));
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    fireEvent.click(screen.getByRole("button", { name: "Install" }));

    await screen.findByRole("region", { name: "Installed" });
    expect(commands.installLauncher).toHaveBeenCalledWith({
      directory: "D:\\Games\\Licht",
      shortcuts: false,
    });
  });

  it("shows why the setup failed and tries the same options again", async () => {
    commands.getInstallerState.mockResolvedValue(fresh);
    commands.installLauncher
      .mockRejectedValueOnce("The setup failed with code 2.")
      .mockResolvedValueOnce(undefined);

    renderScreen();

    fireEvent.click(await screen.findByRole("button", { name: "Install" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The setup failed with code 2.",
    );
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));

    await screen.findByRole("region", { name: "Installed" });
    expect(commands.installLauncher).toHaveBeenCalledTimes(2);
    expect(commands.installLauncher).toHaveBeenLastCalledWith({
      directory: fresh.defaultDirectory,
      shortcuts: true,
    });
  });

  it("goes back to the options after a failure", async () => {
    commands.getInstallerState.mockResolvedValue(fresh);
    commands.installLauncher
      .mockRejectedValueOnce("Choose a full folder path.")
      .mockResolvedValueOnce(undefined);

    renderScreen();

    fireEvent.click(
      await screen.findByRole("button", { name: "Customize installation" }),
    );
    fireEvent.change(screen.getByLabelText("Install folder"), {
      target: { value: "Games" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    fireEvent.click(screen.getByRole("button", { name: "Install" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Change options" }),
    );

    expect(screen.getByLabelText("Install folder")).toHaveValue("Games");
    fireEvent.change(screen.getByLabelText("Install folder"), {
      target: { value: "D:\\Games\\Licht" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    fireEvent.click(screen.getByRole("button", { name: "Install" }));

    await screen.findByRole("region", { name: "Installed" });
    expect(commands.installLauncher).toHaveBeenLastCalledWith({
      directory: "D:\\Games\\Licht",
      shortcuts: true,
    });
  });

  it("closes the installer once it is done", async () => {
    commands.getInstallerState.mockResolvedValue(fresh);
    commands.installLauncher.mockResolvedValue(undefined);

    renderScreen();

    fireEvent.click(await screen.findByRole("button", { name: "Install" }));
    const installed = await screen.findByRole("region", { name: "Installed" });
    fireEvent.click(within(installed).getByRole("button", { name: "Finish" }));

    await waitFor(() => expect(windowApi.closeWindow).toHaveBeenCalled());
  });
});
