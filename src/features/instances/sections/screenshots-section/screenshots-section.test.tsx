import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { mockVirtualListLayout } from "@/features/instances/tests/support/virtual-list-layout";
import type { InstanceScreenshot } from "@/lib/generated/InstanceScreenshot";

import { ScreenshotsSection } from "./screenshots-section";

const listInstanceScreenshots = vi.hoisted(() => vi.fn());

vi.mock("@/api/commands", () => ({ listInstanceScreenshots }));
vi.mock("@tauri-apps/api/core", () => ({
  convertFileSrc: (path: string) => `asset://localhost/${path}`,
}));

const screenshots: InstanceScreenshot[] = [
  {
    name: "2026-12-08_10.00.00.png",
    path: "/instances/classic/screenshots/2026-12-08_10.00.00.png",
    modified: 1_765_188_000_000,
  },
  {
    name: "2026-12-01_09.00.00.png",
    path: "/instances/classic/screenshots/2026-12-01_09.00.00.png",
    modified: 1_764_579_600_000,
  },
];

function renderSection(folder: string | null) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <QueryClientProvider client={client}>
      <ScreenshotsSection folder={folder} />
    </QueryClientProvider>,
  );
}

describe("ScreenshotsSection", () => {
  let restoreLayout: () => void;

  beforeEach(() => {
    listInstanceScreenshots.mockReset();
    restoreLayout = mockVirtualListLayout();
  });

  afterEach(() => {
    restoreLayout();
  });

  it("asks to select an instance when none is selected", () => {
    renderSection(null);
    expect(
      screen.getByText("Select an instance to see its screenshots."),
    ).toBeInTheDocument();
    expect(listInstanceScreenshots).not.toHaveBeenCalled();
  });

  it("explains how to take one when the instance has none", async () => {
    listInstanceScreenshots.mockResolvedValue([]);
    renderSection("classic");
    expect(
      await screen.findByRole("status", { name: "No screenshots yet" }),
    ).toBeInTheDocument();
    expect(listInstanceScreenshots).toHaveBeenCalledWith("classic");
  });

  it("shows an error when the screenshots cannot be listed", async () => {
    listInstanceScreenshots.mockRejectedValue(new Error("denied"));
    renderSection("classic");
    expect(
      await screen.findByText("Could not list the screenshots."),
    ).toBeInTheDocument();
  });

  it("shows each screenshot in the order it was listed", async () => {
    listInstanceScreenshots.mockResolvedValue(screenshots);
    renderSection("classic");
    const list = await screen.findByRole("list", { name: "Screenshots" });
    const images = within(list).getAllByRole("img");
    expect(images.map((image) => image.getAttribute("alt"))).toEqual([
      "2026-12-08_10.00.00.png",
      "2026-12-01_09.00.00.png",
    ]);
    expect(images[0]).toHaveAttribute(
      "src",
      "asset://localhost//instances/classic/screenshots/2026-12-08_10.00.00.png",
    );
  });

  it("opens a screenshot in a viewer and closes it again", async () => {
    listInstanceScreenshots.mockResolvedValue(screenshots);
    renderSection("classic");
    fireEvent.click(
      await screen.findByRole("button", {
        name: "Open 2026-12-01_09.00.00.png",
      }),
    );

    const viewer = await screen.findByRole("dialog", {
      name: "2026-12-01_09.00.00.png",
    });
    expect(within(viewer).getByRole("img")).toHaveAttribute(
      "alt",
      "2026-12-01_09.00.00.png",
    );

    fireEvent.click(within(viewer).getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});
