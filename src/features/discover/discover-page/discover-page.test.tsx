import { focusManager } from "@tanstack/react-query";
import {
  act,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";

import { mockListLayout } from "@/features/discover/fixtures/list-layout";
import {
  modpackListItem,
  modpackSearchPage,
} from "@/features/discover/fixtures/modpacks";
import { DEFAULT_SEARCH_FILTERS } from "@/features/discover/lib/discover-search";
import {
  invoke,
  mockContextMenuCommands,
  renderAt,
  setupInstancesPageTests,
} from "@/features/instances/tests/support/render-instances";

const BOTH_SOURCES = ["modrinth", "curseforge"];
/** `categories=["magic"]` as the router writes it into the URL. */
const MAGIC = encodeURIComponent(JSON.stringify(["magic"]));

/** Answers `modpack_sources` (both by default), then defers to `implement`. */
function mockDiscover(
  implement: (command: string, args?: unknown) => unknown,
  sources: string[] = BOTH_SOURCES,
) {
  mockContextMenuCommands((command, args) =>
    command === "modpack_sources"
      ? Promise.resolve(sources)
      : implement(command, args),
  );
}

function mockSearch(respond: () => Promise<unknown>) {
  mockDiscover((command) =>
    command === "search_projects" ? respond() : undefined,
  );
}

/** Page `n` of three, each with its own two packs. */
function pageOf(args: unknown) {
  const page =
    args !== null && typeof args === "object" && "page" in args
      ? Number(args.page)
      : 1;
  return modpackSearchPage({
    page,
    pageCount: 3,
    items: [
      modpackListItem({ id: `${page}-a`, name: `Pack ${page}A` }),
      modpackListItem({ id: `${page}-b`, name: `Pack ${page}B` }),
    ],
  });
}

function requestedPages() {
  return searchCalls().map(([, args]) =>
    args !== null && typeof args === "object" && "page" in args
      ? args.page
      : undefined,
  );
}

function searchCalls() {
  return invoke.mock.calls.filter(([command]) => command === "search_projects");
}

describe("Discover page", () => {
  setupInstancesPageTests();
  beforeEach(() => {
    mockListLayout();
  });

  it("opens from the navigation as a full-width store list", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage()));
    const { router } = await renderAt("/");

    const navigation = screen.getByRole("navigation", {
      name: "Main navigation",
    });
    fireEvent.click(
      within(navigation).getByRole("button", { name: "Discover" }),
    );

    const results = await screen.findByRole("region", { name: "Modpacks" });
    expect(router.state.location.pathname).toBe("/discover/modpacks");
    expect(
      within(navigation).getByRole("button", { name: "Discover" }),
    ).toHaveAttribute("aria-current", "page");
    expect(
      await within(results).findByRole("link", { name: /All the Mods 9/ }),
    ).toHaveAttribute("href", "/discover/modpacks/curseforge/381671");
    expect(
      screen.queryByRole("navigation", { name: "Instances" }),
    ).not.toBeInTheDocument();
    expect(searchCalls()).toContainEqual([
      "search_projects",
      { query: "", page: 1, filters: DEFAULT_SEARCH_FILTERS },
    ]);
  });

  it("returns from a pack page to the last search through the navigation", async () => {
    mockDiscover((command) => {
      if (command === "search_projects") {
        return Promise.resolve(modpackSearchPage());
      }
      return new Promise(() => {});
    });
    const { router } = await renderAt(
      `/discover/modpacks?q=atm&categories=${MAGIC}`,
    );

    fireEvent.click(
      await screen.findByRole("link", { name: /All the Mods 9/ }),
    );
    await waitFor(() =>
      expect(router.state.location.pathname).toBe(
        "/discover/modpacks/curseforge/381671",
      ),
    );
    const navigation = screen.getByRole("navigation", {
      name: "Main navigation",
    });
    fireEvent.click(
      within(navigation).getByRole("button", { name: "Discover" }),
    );

    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/discover/modpacks"),
    );
    expect(router.state.location.search).toEqual({
      q: "atm",
      categories: ["magic"],
    });
  });

  it("keeps the current results while typing and replaces them once typing pauses", async () => {
    mockDiscover((command, args) => {
      if (command !== "search_projects") return undefined;
      const query =
        args && typeof args === "object" && "query" in args ? args.query : "";
      return Promise.resolve(
        modpackSearchPage({
          pageCount: 1,
          items: [
            query === "cobble"
              ? modpackListItem({ id: "42", name: "Cobble Pack" })
              : modpackListItem({ name: "Initial Pack" }),
          ],
        }),
      );
    });
    const { router } = await renderAt("/discover/modpacks");

    const initial = await screen.findByRole("link", { name: /Initial Pack/ });
    const input = screen.getByRole("searchbox", { name: "Search modpacks" });
    fireEvent.change(input, { target: { value: "cob" } });
    fireEvent.change(input, { target: { value: " cobble " } });
    expect(input).toHaveValue(" cobble ");
    expect(initial).toBeInTheDocument();
    expect(searchCalls()).toHaveLength(1);

    await waitFor(() =>
      expect(router.state.location.search).toEqual({ q: "cobble" }),
    );
    await waitFor(() =>
      expect(searchCalls()).toContainEqual([
        "search_projects",
        { query: "cobble", page: 1, filters: DEFAULT_SEARCH_FILTERS },
      ]),
    );
    expect(
      await screen.findByRole("link", { name: /Cobble Pack/ }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Initial Pack/ })).toBeNull();
    expect(searchCalls()).toHaveLength(2);
  });

  it("loads the following pages as the end of the list comes into view", async () => {
    mockDiscover((command, args) =>
      command === "search_projects" ? Promise.resolve(pageOf(args)) : undefined,
    );
    await renderAt("/discover/modpacks?q=atm");

    const results = await screen.findByRole("region", { name: "Modpacks" });
    expect(
      await within(results).findByRole("link", { name: /Pack 3B/ }),
    ).toBeInTheDocument();
    expect(requestedPages()).toEqual([1, 2, 3]);
    expect(searchCalls()).toContainEqual([
      "search_projects",
      { query: "atm", page: 3, filters: DEFAULT_SEARCH_FILTERS },
    ]);
    expect(within(results).queryByRole("status")).not.toBeInTheDocument();
  });

  it("offers a retry when the next page fails", async () => {
    let failSecondPage = true;
    mockDiscover((command, args) => {
      if (command !== "search_projects") return undefined;
      const page = pageOf(args);
      if (page.page === 2 && failSecondPage) {
        failSecondPage = false;
        return Promise.reject("HTTP request failed");
      }
      return Promise.resolve({ ...page, pageCount: 2 });
    });
    await renderAt("/discover/modpacks");

    const results = await screen.findByRole("region", { name: "Modpacks" });
    const alert = await within(results).findByRole("alert");
    expect(alert).toHaveTextContent("Could not load more modpacks.");
    expect(
      within(results).getByRole("link", { name: /Pack 1A/ }),
    ).toBeVisible();
    expect(requestedPages()).toEqual([1, 2]);

    fireEvent.click(within(alert).getByRole("button", { name: "Retry" }));

    expect(
      await within(results).findByRole("link", { name: /Pack 2B/ }),
    ).toBeInTheDocument();
    expect(requestedPages()).toEqual([1, 2, 2]);
  });

  it("searches with the filters in the URL", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage()));
    await renderAt(
      `/discover/modpacks?q=atm&loaders=${encodeURIComponent(JSON.stringify(["fabric"]))}&categories=${MAGIC}&source=curseforge&sort=updated`,
    );

    expect(
      await screen.findByRole("button", { name: "Magic" }),
    ).toHaveAttribute("aria-pressed", "true");
    await waitFor(() =>
      expect(searchCalls()).toContainEqual([
        "search_projects",
        {
          query: "atm",
          page: 1,
          filters: {
            kind: "modpack",
            gameVersion: null,
            loaders: ["fabric"],
            categories: ["magic"],
            source: "curseforge",
            sort: "updated",
          },
        },
      ]),
    );
  });

  it("applies a filter from the sidebar and starts a new search", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage({ pageCount: 1 })));
    const { router } = await renderAt("/discover/modpacks?q=atm");

    const filters = await screen.findByRole("complementary", {
      name: "Filters",
    });
    fireEvent.click(within(filters).getByRole("button", { name: "Quests" }));
    await waitFor(() =>
      expect(router.state.location.search).toEqual({
        q: "atm",
        categories: ["quests"],
      }),
    );
    // A second category narrows to packs that have both.
    fireEvent.click(within(filters).getByRole("button", { name: "Magic" }));

    await waitFor(() =>
      expect(router.state.location.search).toEqual({
        q: "atm",
        categories: ["magic", "quests"],
      }),
    );
    await waitFor(() =>
      expect(searchCalls()).toContainEqual([
        "search_projects",
        {
          query: "atm",
          page: 1,
          filters: {
            ...DEFAULT_SEARCH_FILTERS,
            categories: ["magic", "quests"],
          },
        },
      ]),
    );
  });

  it("sorts from the control next to the search box", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage()));
    const { router } = await renderAt(
      `/discover/modpacks?q=atm&categories=${MAGIC}`,
    );

    fireEvent.click(await screen.findByRole("combobox", { name: "Sort by" }));
    fireEvent.click(
      await screen.findByRole("option", { name: "Recently updated" }),
    );

    await waitFor(() =>
      expect(router.state.location.search).toEqual({
        q: "atm",
        categories: ["magic"],
        sort: "updated",
      }),
    );
    expect(
      within(
        screen.getByRole("complementary", { name: "Filters" }),
      ).queryByRole("combobox", { name: "Sort by" }),
    ).not.toBeInTheDocument();
  });

  it("keeps the filters when the search text changes", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage()));
    const { router } = await renderAt(
      `/discover/modpacks?loaders=${encodeURIComponent(JSON.stringify(["quilt"]))}`,
    );

    fireEvent.change(
      await screen.findByRole("searchbox", { name: "Search modpacks" }),
      { target: { value: "sky" } },
    );

    await waitFor(() =>
      expect(router.state.location.search).toEqual({
        q: "sky",
        loaders: ["quilt"],
      }),
    );
  });

  it("quietly searches Modrinth only when CurseForge is not offered", async () => {
    mockDiscover(
      (command) =>
        command === "search_projects"
          ? Promise.resolve(modpackSearchPage({ pageCount: 1 }))
          : undefined,
      ["modrinth"],
    );
    await renderAt("/discover/modpacks?source=curseforge");

    const filters = await screen.findByRole("complementary", {
      name: "Filters",
    });
    await waitFor(() =>
      expect(searchCalls()).toContainEqual([
        "search_projects",
        { query: "", page: 1, filters: DEFAULT_SEARCH_FILTERS },
      ]),
    );
    expect(
      within(filters).queryByRole("combobox", { name: "Source" }),
    ).not.toBeInTheDocument();
    expect(screen.queryByText(/LICHT_|API key/)).not.toBeInTheDocument();
  });

  it("says so when CurseForge results could not load", async () => {
    mockSearch(() =>
      Promise.resolve(
        modpackSearchPage({ pageCount: 1, unavailableSources: ["curseforge"] }),
      ),
    );
    await renderAt("/discover/modpacks");

    const results = await screen.findByRole("region", { name: "Modpacks" });
    expect(
      await within(results).findByText(
        "CurseForge results couldn't load right now. Showing the rest.",
      ),
    ).toBeInTheDocument();
    expect(
      within(results).getByRole("link", { name: /Fabulously Optimized/ }),
    ).toBeInTheDocument();
  });

  it("keeps loading pages after one came back without a failed source", async () => {
    mockDiscover((command, args) => {
      if (command !== "search_projects") return undefined;
      const page = pageOf(args);
      // Page 2 misses CurseForge, so it only counts Modrinth's two pages.
      return Promise.resolve(
        page.page === 2
          ? { ...page, pageCount: 2, unavailableSources: ["curseforge"] }
          : page,
      );
    });
    await renderAt("/discover/modpacks");

    const results = await screen.findByRole("region", { name: "Modpacks" });
    expect(
      await within(results).findByRole("link", { name: /Pack 3B/ }),
    ).toBeInTheDocument();
    expect(requestedPages()).toEqual([1, 2, 3]);
  });

  it("does not show the previous results while a new search loads", async () => {
    mockDiscover((command, args) => {
      if (command !== "search_projects") return undefined;
      const filters =
        args !== null && typeof args === "object" && "filters" in args
          ? (args.filters as { categories: string[] })
          : { categories: [] };
      // The filtered search never answers, so it stays loading.
      return filters.categories.length === 0
        ? Promise.resolve(modpackSearchPage({ pageCount: 1 }))
        : new Promise(() => {});
    });
    await renderAt("/discover/modpacks");

    const results = await screen.findByRole("region", { name: "Modpacks" });
    await within(results).findByRole("link", { name: /Fabulously Optimized/ });
    fireEvent.click(screen.getByRole("button", { name: "Magic" }));

    await waitFor(() =>
      expect(
        within(results).queryByRole("link", { name: /Fabulously Optimized/ }),
      ).not.toBeInTheDocument(),
    );
    expect(results).toHaveAttribute("aria-busy", "true");
  });

  it("does not reload every loaded page when the window regains focus", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage({ pageCount: 1 })));
    await renderAt("/discover/modpacks");
    await screen.findByRole("link", { name: /Fabulously Optimized/ });
    const before = searchCalls().length;
    // Only Date is faked: the results are now older than their fresh window.
    vi.useFakeTimers({ toFake: ["Date"] });
    onTestFinished(() => {
      vi.useRealTimers();
    });
    vi.setSystemTime(Date.now() + 60 * 60_000);

    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });

    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(searchCalls()).toHaveLength(before);
  });

  it("reports a partial search when the available store has no matches", async () => {
    mockSearch(() =>
      Promise.resolve(
        modpackSearchPage({
          items: [],
          pageCount: 0,
          unavailableSources: ["curseforge"],
        }),
      ),
    );
    await renderAt("/discover/modpacks?q=magic");
    const status = await screen.findByRole("status", {
      name: "Search incomplete",
    });
    expect(status).toHaveTextContent("CurseForge");
    expect(status).not.toHaveTextContent("Showing the rest");
    expect(screen.queryByText("No modpacks found")).not.toBeInTheDocument();
  });

  it("explains when nothing matches", async () => {
    mockSearch(() =>
      Promise.resolve(modpackSearchPage({ items: [], pageCount: 0 })),
    );
    await renderAt("/discover/modpacks?q=zzzz");

    expect(
      await screen.findByRole("status", { name: "No modpacks found" }),
    ).toBeInTheDocument();
  });

  it("shows a friendly error when the search fails", async () => {
    mockSearch(() => Promise.reject("HTTP request failed"));
    await renderAt("/discover/modpacks");

    const error = await screen.findByRole("status", {
      name: "Could not load modpacks",
    });
    expect(error).toHaveTextContent(
      "The network request failed. Check your connection and try again.",
    );
  });

  it("drops pending input when switching between tabs with the same query", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage()));
    const { router } = await renderAt("/discover/modpacks");
    const input = await screen.findByRole("searchbox", {
      name: "Search modpacks",
    });
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    onTestFinished(() => {
      vi.useRealTimers();
    });
    fireEvent.change(input, { target: { value: "pending" } });
    await act(async () => {
      fireEvent.mouseDown(screen.getByRole("tab", { name: "Mods" }));
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(router.state.location.pathname).toBe("/discover/mods");
    await act(async () => {
      await vi.advanceTimersByTimeAsync(350);
    });
    expect(screen.getByRole("searchbox", { name: "Search mods" })).toHaveValue(
      "",
    );
    expect(router.state.location.search).toEqual({});
    expect(searchCalls()).not.toContainEqual([
      "search_projects",
      expect.objectContaining({ query: "pending" }),
    ]);
  });

  it("switches tabs to another kind, each keeping its own search", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage()));
    const { router } = await renderAt("/discover/modpacks?q=atm");
    await screen.findByRole("region", { name: "Modpacks" });

    fireEvent.mouseDown(screen.getByRole("tab", { name: "Mods" }));

    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/discover/mods"),
    );
    expect(router.state.location.search).toEqual({});
    expect(
      await screen.findByRole("searchbox", { name: "Search mods" }),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(searchCalls()).toContainEqual([
        "search_projects",
        {
          query: "",
          page: 1,
          filters: { ...DEFAULT_SEARCH_FILTERS, kind: "mod" },
        },
      ]),
    );

    fireEvent.mouseDown(screen.getByRole("tab", { name: "Modpacks" }));

    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/discover/modpacks"),
    );
    expect(router.state.location.search).toEqual({ q: "atm" });
  });

  it("returns through the navigation to the tab used last", async () => {
    mockDiscover((command) => {
      if (command === "search_projects") {
        return Promise.resolve(modpackSearchPage());
      }
      return new Promise(() => {});
    });
    const { router } = await renderAt("/discover/mods?q=sodium");

    fireEvent.click(
      await screen.findByRole("link", { name: /All the Mods 9/ }),
    );
    await waitFor(() =>
      expect(router.state.location.pathname).toBe(
        "/discover/mods/curseforge/381671",
      ),
    );
    fireEvent.click(
      within(
        screen.getByRole("navigation", { name: "Main navigation" }),
      ).getByRole("button", { name: "Discover" }),
    );

    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/discover/mods"),
    );
    expect(router.state.location.search).toEqual({ q: "sodium" });
  });

  it("links each result to its page under the kind", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage()));
    await renderAt("/discover/shaders");

    const results = await screen.findByRole("region", { name: "Shaders" });
    expect(
      await within(results).findByRole("link", { name: /All the Mods 9/ }),
    ).toHaveAttribute("href", "/discover/shaders/curseforge/381671");
  });

  it("offers only the filters a kind has", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage()));
    await renderAt("/discover/resource-packs");

    const filters = await screen.findByRole("complementary", {
      name: "Filters",
    });
    expect(
      within(filters).queryByRole("region", { name: "Loader" }),
    ).not.toBeInTheDocument();
    const resolution = within(filters).getByRole("region", {
      name: "Resolution",
    });
    expect(
      within(resolution).getByRole("button", { name: "512x or higher" }),
    ).toBeInTheDocument();
    expect(
      within(
        within(filters).getByRole("region", { name: "Category" }),
      ).queryByRole("button", { name: "16x" }),
    ).not.toBeInTheDocument();
    expect(
      within(filters).queryByRole("button", { name: "Kitchen sink" }),
    ).not.toBeInTheDocument();
  });

  it("drops a link's filters that the kind does not have", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage()));
    await renderAt(
      `/discover/shaders?loaders=${encodeURIComponent(JSON.stringify(["fabric"]))}&categories=${MAGIC}`,
    );

    await waitFor(() =>
      expect(searchCalls()).toContainEqual([
        "search_projects",
        {
          query: "",
          page: 1,
          filters: { ...DEFAULT_SEARCH_FILTERS, kind: "shader" },
        },
      ]),
    );
  });

  it("opens a search link without a kind on the modpacks tab", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage()));
    const { router } = await renderAt(`/discover?q=atm&categories=${MAGIC}`);

    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/discover/modpacks"),
    );
    expect(router.state.location.search).toEqual({
      q: "atm",
      categories: ["magic"],
    });
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("search_projects", {
        query: "atm",
        page: 1,
        filters: {
          ...DEFAULT_SEARCH_FILTERS,
          categories: ["magic"],
        },
      }),
    );
  });

  it("explains an address with an unknown kind without searching", async () => {
    mockSearch(() => Promise.resolve(modpackSearchPage()));
    await renderAt("/discover/plugins");

    expect(
      await screen.findByRole("status", { name: "Page not found" }),
    ).toBeInTheDocument();
    expect(searchCalls()).toEqual([]);
  });
});
