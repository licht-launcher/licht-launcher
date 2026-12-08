import { describe, expect, it } from "vitest";

import {
  chunkRows,
  SCREENSHOT_GRID_MAX_COLUMNS,
  screenshotColumns,
} from "./screenshot-grid";

describe("screenshotColumns", () => {
  it("keeps at least one column, even with no width", () => {
    expect(screenshotColumns(0)).toBe(1);
    expect(screenshotColumns(100)).toBe(1);
  });

  it("adds a column each time another tile and its gap fit", () => {
    expect(screenshotColumns(459)).toBe(1);
    expect(screenshotColumns(460)).toBe(2);
    expect(screenshotColumns(708)).toBe(3);
  });

  it("caps the column count on very wide grids", () => {
    expect(screenshotColumns(10_000)).toBe(SCREENSHOT_GRID_MAX_COLUMNS);
  });
});

describe("chunkRows", () => {
  it("splits items into full rows and a shorter last row", () => {
    expect(chunkRows(["a", "b", "c", "d", "e"], 2)).toEqual([
      ["a", "b"],
      ["c", "d"],
      ["e"],
    ]);
  });

  it("returns no rows for no items", () => {
    expect(chunkRows([], 3)).toEqual([]);
  });
});
