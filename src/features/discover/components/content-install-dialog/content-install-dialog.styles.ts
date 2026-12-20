export const contentInstallDialogStyles = {
  state: "flex items-center justify-center py-8",
  list: "-mx-1 flex max-h-80 flex-col gap-1 overflow-y-auto px-1",
  row: "flex items-center gap-3 rounded-lg px-2 py-2",
  disabledRow: "opacity-60",
  text: "flex min-w-0 flex-1 flex-col",
  name: "truncate text-sm font-medium",
  detail: "truncate text-xs text-muted-foreground",
} as const;
