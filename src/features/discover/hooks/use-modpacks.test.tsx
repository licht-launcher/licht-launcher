import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { getProject, listModpackVersions } from "@/api/commands";
import {
  modpackDetails,
  modpackVersions,
} from "@/features/discover/fixtures/modpacks";
import {
  useModpackVersions,
  useProject,
} from "@/features/discover/hooks/use-modpacks";
import type { ModpackSource } from "@/lib/generated/ModpackSource";

vi.mock("@/api/commands", () => ({
  getProject: vi.fn(),
  listModpackVersions: vi.fn(),
}));

function renderQueries(
  source: ModpackSource,
  details: boolean,
  versions: boolean,
) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return renderHook(
    (enabled) => ({
      project: useProject(source, "mod", "42", enabled.details),
      builds: useModpackVersions(source, "mod", "42", enabled.versions),
    }),
    {
      initialProps: { details, versions },
      wrapper: ({ children }: { children: ReactNode }) => (
        <QueryClientProvider client={client}>{children}</QueryClientProvider>
      ),
    },
  );
}

describe("Discover version requests", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(1_700_000_000_000);
    vi.mocked(listModpackVersions).mockResolvedValue(modpackVersions());
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.resetAllMocks();
  });

  it("keeps the builds supplied by Modrinth when an older request finishes late", async () => {
    const builds = modpackVersions();
    let finish: (() => void) | undefined;
    vi.mocked(listModpackVersions).mockReturnValueOnce(
      new Promise((resolve) => {
        finish = () => resolve(builds.slice(1));
      }),
    );
    vi.mocked(getProject).mockResolvedValue(
      modpackDetails({ id: "42", versions: builds }),
    );
    const view = renderQueries("modrinth", false, true);
    await waitFor(() => expect(listModpackVersions).toHaveBeenCalledOnce());
    view.rerender({ details: true, versions: true });
    await waitFor(() =>
      expect(view.result.current.builds.data).toEqual(builds),
    );
    await act(async () => finish?.());
    await waitFor(() =>
      expect(view.result.current.builds.isFetching).toBe(false),
    );
    expect(view.result.current.builds.data).toEqual(builds);
  });

  it("reuses the mixed project's builds when both queries expire together", async () => {
    vi.mocked(getProject).mockResolvedValue(
      modpackDetails({ id: "42", versions: modpackVersions() }),
    );
    const view = renderQueries("modrinth", true, false);
    await waitFor(() =>
      expect(view.result.current.project.isSuccess).toBe(true),
    );
    view.rerender({ details: false, versions: false });
    vi.setSystemTime(Date.now() + 6 * 60_000);
    view.rerender({ details: true, versions: true });
    await waitFor(() => expect(getProject).toHaveBeenCalledTimes(2));
    await waitFor(() =>
      expect(view.result.current.project.isFetching).toBe(false),
    );
    expect(listModpackVersions).not.toHaveBeenCalled();
    expect(view.result.current.builds.data).toEqual(modpackVersions());
  });

  it("uses the refreshed CurseForge title when reopening an expired project", async () => {
    const project = modpackDetails({ source: "curseforge", id: "42" });
    vi.mocked(getProject)
      .mockResolvedValueOnce(project)
      .mockResolvedValueOnce({ ...project, name: "Renamed" });
    const view = renderQueries("curseforge", true, false);
    await waitFor(() =>
      expect(view.result.current.project.isSuccess).toBe(true),
    );
    view.rerender({ details: false, versions: false });
    vi.setSystemTime(Date.now() + 6 * 60_000);
    view.rerender({ details: true, versions: true });
    await waitFor(() =>
      expect(view.result.current.builds.isSuccess).toBe(true),
    );
    expect(listModpackVersions).toHaveBeenCalledWith(
      "curseforge",
      "mod",
      "42",
      "Renamed",
    );
  });

  it("loads files independently if refreshing the CurseForge details fails", async () => {
    vi.mocked(getProject)
      .mockResolvedValueOnce(modpackDetails({ source: "curseforge", id: "42" }))
      .mockRejectedValueOnce(new Error("Details unavailable"));
    const view = renderQueries("curseforge", true, false);
    await waitFor(() =>
      expect(view.result.current.project.isSuccess).toBe(true),
    );
    view.rerender({ details: false, versions: false });
    vi.setSystemTime(Date.now() + 6 * 60_000);
    view.rerender({ details: true, versions: true });
    await waitFor(() =>
      expect(view.result.current.builds.isSuccess).toBe(true),
    );
    expect(view.result.current.project.isError).toBe(true);
    expect(listModpackVersions).toHaveBeenCalledWith("curseforge", "mod", "42");
  });

  it("lets Rust resolve the title if only the versions are requested after expiry", async () => {
    vi.mocked(getProject).mockResolvedValue(
      modpackDetails({ source: "curseforge", id: "42" }),
    );
    const view = renderQueries("curseforge", true, false);
    await waitFor(() =>
      expect(view.result.current.project.isSuccess).toBe(true),
    );
    vi.setSystemTime(Date.now() + 6 * 60_000);
    view.rerender({ details: false, versions: true });
    await waitFor(() =>
      expect(view.result.current.builds.isSuccess).toBe(true),
    );
    expect(listModpackVersions).toHaveBeenCalledWith(
      "curseforge",
      "mod",
      "42",
      undefined,
    );
  });
});
