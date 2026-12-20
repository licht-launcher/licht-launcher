import { WelcomeView } from "@installer/features/setup/components/welcome-view";
import type { InstallerState } from "@installer/lib/generated/InstallerState";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { openDocument } = vi.hoisted(() => ({ openDocument: vi.fn() }));

vi.mock("@installer/api/commands", () => ({ openDocument }));

const state: InstallerState = {
  version: "0.4.0",
  bundled: true,
  defaultDirectory: "C:\\Licht Launcher",
  installed: null,
};

function renderView(current = state) {
  const onInstall = vi.fn();
  const onCustomize = vi.fn();
  render(
    <QueryClientProvider client={new QueryClient()}>
      <WelcomeView
        state={current}
        onInstall={onInstall}
        onCustomize={onCustomize}
      />
    </QueryClientProvider>,
  );
  return { onInstall, onCustomize };
}

describe("WelcomeView", () => {
  beforeEach(() => {
    openDocument.mockReset();
  });

  it("installs or customizes from the first screen", () => {
    const { onInstall, onCustomize } = renderView();

    expect(
      screen.getByRole("heading", { name: "Licht Launcher" }),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Install" }));
    fireEvent.click(
      screen.getByRole("button", { name: "Customize installation" }),
    );

    expect(onInstall).toHaveBeenCalledTimes(1);
    expect(onCustomize).toHaveBeenCalledTimes(1);
  });

  it("mentions the installed version", () => {
    renderView({
      ...state,
      installed: { version: "0.3.1", directory: "D:\\Licht" },
    });

    expect(
      screen.getByText("Version 0.4.0 · version 0.3.1 is installed"),
    ).toBeInTheDocument();
  });

  it("opens the Terms of Use and the Privacy Policy", async () => {
    openDocument.mockResolvedValue(undefined);
    renderView();

    fireEvent.click(screen.getByRole("button", { name: "Terms of Use" }));
    fireEvent.click(screen.getByRole("button", { name: "Privacy Policy" }));

    await waitFor(() => expect(openDocument).toHaveBeenCalledTimes(2));
    expect(openDocument).toHaveBeenNthCalledWith(1, "terms");
    expect(openDocument).toHaveBeenNthCalledWith(2, "privacy");
  });

  it("says when a document cannot open", async () => {
    openDocument.mockRejectedValue("no browser");
    renderView();

    fireEvent.click(screen.getByRole("button", { name: "Terms of Use" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Could not open it: no browser",
    );
  });
});
