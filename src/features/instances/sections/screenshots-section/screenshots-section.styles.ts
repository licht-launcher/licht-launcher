export const screenshotsSectionStyles = {
  root: "flex min-h-0 flex-1 flex-col overflow-hidden rounded-lg border border-border/60 bg-black/20",
  message: "p-3 text-sm leading-normal text-muted-foreground",
  progress: "h-px rounded-none",
  errorText: "p-3 text-sm leading-normal text-destructive",
  scrollArea: "min-h-0 flex-1",
  list: "flex flex-col p-3",
  /** `gap-3` here and below must match `SCREENSHOT_GRID_GAP`. */
  row: "grid gap-3 pb-3",
  /** Indexed by column count minus one, up to `SCREENSHOT_GRID_MAX_COLUMNS`. */
  columns: [
    "grid-cols-1",
    "grid-cols-2",
    "grid-cols-3",
    "grid-cols-4",
    "grid-cols-5",
    "grid-cols-6",
  ],
  tile: "group flex min-w-0 cursor-pointer flex-col gap-1.5 rounded-md text-left outline-none focus-visible:ring-2 focus-visible:ring-ring",
  thumbnailFrame:
    "aspect-video w-full overflow-hidden rounded-md border border-border/60 bg-muted",
  thumbnail: "size-full object-cover transition-opacity group-hover:opacity-85",
  thumbnailFallback:
    "flex size-full items-center justify-center text-muted-foreground",
  thumbnailFallbackIcon: "size-6",
  tileName:
    "truncate text-xs font-medium text-muted-foreground group-hover:text-foreground",
  viewer: "flex flex-col gap-3 sm:max-w-4xl",
  viewerHeader: "pr-8",
  viewerTitle: "truncate",
  viewerImageFrame:
    "aspect-video w-full overflow-hidden rounded-md bg-black/40",
  viewerImage: "size-full object-contain",
} as const;
