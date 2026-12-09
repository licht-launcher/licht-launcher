export const discoverPageStyles = {
  root: "flex min-h-0 flex-1 flex-col gap-4 overflow-hidden p-4",
  header: "flex shrink-0 flex-wrap items-center justify-between gap-3",
  title: "flex items-center gap-2 text-lg font-semibold",
  titleIcon: "size-5 text-muted-foreground",
  controls: "flex w-full max-w-lg items-center gap-2",
  search: "min-w-0 flex-1",
  tabs: "flex min-h-0 flex-1 flex-col gap-4",
  tabsList: "w-fit shrink-0",
  tabsTrigger: "cursor-pointer gap-1.5 px-3",
  // `text-base` undoes the tab panel's `text-sm`, so rows keep their size.
  body: "flex min-h-0 flex-1 gap-4 text-base",
  results: "flex min-h-0 min-w-0 flex-1 flex-col",
  loading: "flex flex-1 items-center justify-center",
  notice:
    "flex shrink-0 items-center gap-2 px-1 pb-2 text-xs text-muted-foreground [&_svg]:size-3.5",
} as const;
