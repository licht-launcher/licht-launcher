import { CustomizeView } from "@installer/features/setup/components/customize-view";
import type { InstallerState } from "@installer/lib/generated/InstallerState";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { chooseFolder } = vi.hoisted(() => ({ chooseFolder: vi.fn() }));

vi.mock("@installer/api/window", () => ({ chooseFolder }));

const state: InstallerState = {
  version: "0.4.0",
  bundled: true,
  defaultDirectory: "C:\\Licht Launcher",
  installed: null,
};

function renderView() {
  const onCancel = vi.fn();
  const onInstall = vi.fn();
  render(
    <QueryClientProvider client={new QueryClient()}>
      <CustomizeView
        state={state}
        initial={{ directory: state.defaultDirectory, shortcuts: true }}
        onCancel={onCancel}
        onInstall={onInstall}
      />
    </QueryClientProvider>,
  );
  return { onCancel, onInstall };
}

describe("CustomizeView", () => {
  beforeEach(() => {
    chooseFolder.mockReset();
  });

  it("leaves from the first step", () => {
    const { onCancel } = renderView();

    expect(screen.getByText("Step 1 of 3")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));

    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("takes the folder picked in Browse", async () => {
    chooseFolder.mockResolvedValue("E:\\Apps\\Licht");
    renderView();

    fireEvent.click(screen.getByRole("button", { name: "Browse…" }));

    await waitFor(() =>
      expect(screen.getByLabelText("Install folder")).toHaveValue(
        "E:\\Apps\\Licht",
      ),
    );
    expect(chooseFolder).toHaveBeenCalledWith("C:\\Licht Launcher");
  });

  it("keeps the folder when Browse is cancelled", async () => {
    chooseFolder.mockResolvedValue(null);
    renderView();

    fireEvent.click(screen.getByRole("button", { name: "Browse…" }));

    await waitFor(() => expect(chooseFolder).toHaveBeenCalled());
    expect(screen.getByLabelText("Install folder")).toHaveValue(
      "C:\\Licht Launcher",
    );
  });

  it("says when the folder picker cannot open", async () => {
    chooseFolder.mockRejectedValue("dialog unavailable");
    renderView();

    fireEvent.click(screen.getByRole("button", { name: "Browse…" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Could not open the folder picker: dialog unavailable",
    );
  });

  it("needs a folder to continue", () => {
    renderView();

    fireEvent.change(screen.getByLabelText("Install folder"), {
      target: { value: " " },
    });

    expect(screen.getByRole("button", { name: "Next" })).toBeDisabled();
  });

  it("goes back without losing the choices and sums them up", () => {
    const { onInstall } = renderView();

    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    fireEvent.click(screen.getByRole("switch", { name: "Create shortcuts" }));
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    fireEvent.change(screen.getByLabelText("Install folder"), {
      target: { value: "  D:\\Licht  " },
    });
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    expect(
      screen.getByRole("switch", { name: "Create shortcuts" }),
    ).not.toBeChecked();
    fireEvent.click(screen.getByRole("button", { name: "Next" }));

    expect(screen.getByText("Step 3 of 3")).toBeInTheDocument();
    expect(screen.getByText("D:\\Licht")).toBeInTheDocument();
    expect(screen.getByText("None")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Install" }));
    expect(onInstall).toHaveBeenCalledWith({
      directory: "D:\\Licht",
      shortcuts: false,
    });
  });
});
