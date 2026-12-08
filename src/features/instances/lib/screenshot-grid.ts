/** Narrowest a screenshot tile may get before the grid drops a column. */
export const SCREENSHOT_TILE_MIN_WIDTH = 224;
/** Space between tiles; matches `gap-3` in the section styles. */
export const SCREENSHOT_GRID_GAP = 12;
export const SCREENSHOT_GRID_MAX_COLUMNS = 6;

/** How many tiles fit side by side in a grid `width` pixels wide. */
export function screenshotColumns(width: number): number {
  const fit = Math.floor(
    (width + SCREENSHOT_GRID_GAP) /
      (SCREENSHOT_TILE_MIN_WIDTH + SCREENSHOT_GRID_GAP),
  );
  return Math.min(SCREENSHOT_GRID_MAX_COLUMNS, Math.max(1, fit));
}

/** Splits `items` into rows of `columns` items; the last row may be shorter. */
export function chunkRows<T>(items: readonly T[], columns: number): T[][] {
  const size = Math.max(1, Math.floor(columns));
  const rows: T[][] = [];
  for (let start = 0; start < items.length; start += size) {
    rows.push(items.slice(start, start + size));
  }
  return rows;
}
