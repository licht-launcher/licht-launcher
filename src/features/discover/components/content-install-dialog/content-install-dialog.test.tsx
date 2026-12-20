import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { toast } from "sonner";
import { describe, expect, it, vi } from "vitest";

import {
  modpackDetails,
  modpackVersions,
} from "@/features/discover/fixtures/modpacks";
import type { ContentTarget } from "@/lib/generated/ContentTarget";

import { ContentInstallDialog } from "./content-install-dialog";

const { listContentTargets, installInstanceContent } = vi.hoisted(() => ({
  listContentTargets: vi.fn<() => Promise<ContentTarget[]>>(),
  installInstanceContent: vi.fn<() => Promise<void>>(),
}));

vi.mock("@/api/commands", () => ({
  listContentTargets,
  installInstanceContent,
}));

vi.mock("sonner", async (importOriginal) => {
  const actual = await importOriginal<typeof import("sonner")>();
  return {
    ...actual,
    toast: { ...actual.toast, error: vi.fn(), success: vi.fn() },
  };
});

const sodium = modpackDetails({ id: "AANobbMI", name: "Sodium" });

function target(
  folder: string,
  status: ContentTarget["status"],
): ContentTarget {
  return { folder, name: folder, iconPath: null, status };
}

const targets: ContentTarget[] = [
  target("Building", { type: "incompatible" }),
  target("Fresh", { type: "preparing" }),
  target("Imported", { type: "platformUnknown" }),
  target("Survival", {
    type: "compatible",
    versionId: "v7",
    versionName: "7.0.0",
  }),
];

function renderDialog(versions = modpackVersions()) {
  const onOpenChange = vi.fn();
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  render(
    <QueryClientProvider client={client}>
      <ContentInstallDialog
        open
        onOpenChange={onOpenChange}
        project={sodium}
        kind="mod"
        versions={versions}
      />
    </QueryClientProvider>,
  );
  return onOpenChange;
}

describe("ContentInstallDialog", () => {
  it("lists compatible instances first and says why the others cannot take it", async () => {
    listContentTargets.mockResolvedValue(targets);
    renderDialog();

    const list = await screen.findByRole("list", { name: "Instances" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows.map((row) => row.textContent)).toEqual([
      "Survival7.0.0Install",
      "BuildingNo compatible versionInstall",
      "FreshStill installingInstall",
      "ImportedMinecraft version unknownInstall",
    ]);
    expect(
      screen.getByRole("button", { name: "Install in Survival" }),
    ).toBeEnabled();
    for (const name of ["Building", "Fresh", "Imported"]) {
      expect(
        screen.getByRole("button", { name: `Install in ${name}` }),
      ).toBeDisabled();
    }
    expect(listContentTargets).toHaveBeenCalledWith("mod", modpackVersions());
  });

  it("names the version when only one was picked", async () => {
    listContentTargets.mockResolvedValue(targets);
    const [picked] = modpackVersions();
    renderDialog(picked ? [picked] : []);

    expect(
      await screen.findByText("Pick an instance for 7.0.0."),
    ).toBeInTheDocument();
  });

  it("installs the instance's version and closes", async () => {
    listContentTargets.mockResolvedValue(targets);
    installInstanceContent.mockResolvedValue();
    const onOpenChange = renderDialog();

    fireEvent.click(
      await screen.findByRole("button", { name: "Install in Survival" }),
    );

    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(installInstanceContent).toHaveBeenCalledWith({
      folder: "Survival",
      source: "modrinth",
      kind: "mod",
      projectId: "AANobbMI",
      versionId: "v7",
    });
    expect(toast.success).toHaveBeenCalledWith("Installed Sodium in Survival.");
  });

  it("stays open and reports a failed install", async () => {
    listContentTargets.mockResolvedValue(targets);
    installInstanceContent.mockRejectedValue(
      "a different file named sodium.jar is already in this instance",
    );
    const onOpenChange = renderDialog();

    fireEvent.click(
      await screen.findByRole("button", { name: "Install in Survival" }),
    );

    await waitFor(() =>
      expect(toast.error).toHaveBeenCalledWith(
        "a different file named sodium.jar is already in this instance",
      ),
    );
    expect(onOpenChange).not.toHaveBeenCalled();
    expect(
      screen.getByRole("button", { name: "Install in Survival" }),
    ).toBeEnabled();
  });

  it("explains when the library is empty", async () => {
    listContentTargets.mockResolvedValue([]);
    renderDialog();

    expect(
      await screen.findByRole("status", { name: "No instances yet" }),
    ).toBeInTheDocument();
  });
});
