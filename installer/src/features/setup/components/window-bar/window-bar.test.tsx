import { WindowBar } from "@installer/features/setup/components/window-bar";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const windowApi = vi.hoisted(() => ({
  minimizeWindow: vi.fn(),
  closeWindow: vi.fn(),
}));

vi.mock("@installer/api/window", () => windowApi);

function renderBar() {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <WindowBar />
    </QueryClientProvider>,
  );
}

describe("WindowBar", () => {
  beforeEach(() => {
    windowApi.minimizeWindow.mockReset();
    windowApi.closeWindow.mockReset();
  });

  it("minimizes and closes the window", async () => {
    windowApi.minimizeWindow.mockResolvedValue(undefined);
    windowApi.closeWindow.mockResolvedValue(undefined);
    renderBar();

    fireEvent.click(screen.getByRole("button", { name: "Minimize" }));
    fireEvent.click(screen.getByRole("button", { name: "Close" }));

    await waitFor(() => expect(windowApi.closeWindow).toHaveBeenCalled());
    expect(windowApi.minimizeWindow).toHaveBeenCalled();
  });

  it("says when the window does not respond", async () => {
    windowApi.closeWindow.mockRejectedValue("no window");
    renderBar();

    fireEvent.click(screen.getByRole("button", { name: "Close" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The window did not respond.",
    );
  });
});
