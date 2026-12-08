import { useVirtualizer } from "@tanstack/react-virtual";
import { useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  chunkRows,
  screenshotColumns,
} from "@/features/instances/lib/screenshot-grid";
import type { InstanceScreenshot } from "@/lib/generated/InstanceScreenshot";

/** Virtualizes the screenshot grid by rows, as many tiles per row as fit. */
export function useScreenshotGrid(screenshots: InstanceScreenshot[]) {
  const viewportRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const columns = screenshotColumns(width);
  const rows = useMemo(
    () => chunkRows(screenshots, columns),
    [screenshots, columns],
  );

  useLayoutEffect(() => {
    const viewport = viewportRef.current;
    if (!viewport) return;
    setWidth(viewport.clientWidth);
    const observer = new ResizeObserver(() => {
      setWidth(viewport.clientWidth);
    });
    observer.observe(viewport);
    return () => {
      observer.disconnect();
    };
  }, []);

  const virtualizer = useVirtualizer<HTMLDivElement, HTMLLIElement>({
    count: rows.length,
    getScrollElement: () => viewportRef.current,
    // Only an initial estimate; rows are measured once rendered.
    estimateSize: () => 160,
    getItemKey: (index) => rows[index]?.[0]?.path ?? index,
    overscan: 2,
  });

  return {
    viewportRef,
    columns,
    rows,
    virtualizer,
    virtualRows: virtualizer.getVirtualItems(),
  };
}
