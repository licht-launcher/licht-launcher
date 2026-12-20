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
import { contentUpdatesKey } from "@/features/instances/lib/content-query";
import type { ContentTarget } from "@/lib/generated/ContentTarget";

import { ContentInstallDialog } from "./content-install-dialog";

const { listContentTargets, installInstanceContent } = vi.hoisted(() => ({
  listContentTargets: vi.fn<() => Promise<ContentTarget[]>>(),
  installInstanceContent: vi.fn<() => Promise<string[]>>(),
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
  target("Creative", {
    type: "compatible",
    versionId: "v7",
    versionName: "7.0.0",
    replaces: true,
  }),
  target("Fresh", { type: "preparing" }),
  target("Hardcore", { type: "installed", versionName: "7.0.0" }),
  target("Imported", { type: "platformUnknown" }),
  target("Broken", { type: "unreadable" }),
  target("Survival", {
    type: "compatible",
    versionId: "v7",
    versionName: "7.0.0",
    replaces: false,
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
  return { onOpenChange, client };
}

describe("ContentInstallDialog", () => {
  it("lists compatible instances first and says why the others cannot take it", async () => {
    listContentTargets.mockResolvedValue(targets);
    renderDialog();

    const list = await screen.findByRole("list", { name: "Instances" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows.map((row) => row.textContent)).toEqual([
      "Creative7.0.0 · replaces the installed versionInstall",
      "Survival7.0.0Install",
      "BuildingNo compatible versionInstall",
      "FreshStill installingInstall",
      "Hardcore7.0.0 · already installedInstall",
      "ImportedMinecraft version unknownInstall",
      "BrokenCould not read this instanceInstall",
    ]);
    for (const name of ["Creative", "Survival"]) {
      expect(
        screen.getByRole("button", { name: `Install in ${name}` }),
      ).toBeEnabled();
    }
    for (const name of [
      "Building",
      "Fresh",
      "Hardcore",
      "Imported",
      "Broken",
    ]) {
      expect(
        screen.getByRole("button", { name: `Install in ${name}` }),
      ).toBeDisabled();
    }
    expect(listContentTargets).toHaveBeenCalledWith({
      source: "modrinth",
      kind: "mod",
      projectId: "AANobbMI",
      versions: modpackVersions(),
    });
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
    installInstanceContent.mockResolvedValue([]);
    const { onOpenChange, client } = renderDialog();
    client.setQueryData(contentUpdatesKey("Survival"), []);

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
    // A cached update could now point at an older version than the one installed.
    expect(
      client.getQueryState(contentUpdatesKey("Survival"))?.isInvalidated,
    ).toBe(true);
  });

  it.each([
    [["fabric-api.jar"], "Installed Sodium and 1 dependency in Survival."],
    [
      ["fabric-api.jar", "cloth-config.jar"],
      "Installed Sodium and 2 dependencies in Survival.",
    ],
  ])("counts the dependencies it installed", async (installed, message) => {
    listContentTargets.mockResolvedValue(targets);
    installInstanceContent.mockResolvedValue(installed);
    renderDialog();

    fireEvent.click(
      await screen.findByRole("button", { name: "Install in Survival" }),
    );

    await waitFor(() => expect(toast.success).toHaveBeenCalledWith(message));
  });

  it("stays open and reports a failed install", async () => {
    listContentTargets.mockResolvedValue(targets);
    installInstanceContent.mockRejectedValue(
      "a different file named sodium.jar is already in this instance",
    );
    const { onOpenChange } = renderDialog();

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
