export const customizeViewStyles = {
  root: "flex h-full flex-col gap-6 px-10 pt-2 pb-6",
  header: "flex flex-col gap-1",
  step: "text-xs font-medium tracking-widest text-muted-foreground uppercase",
  title: "font-brand text-2xl font-medium",
  body: "flex flex-1 flex-col gap-3",
  label: "text-sm font-medium",
  description: "text-sm text-muted-foreground",
  folderRow: "flex items-center gap-2",
  folderInput: "flex-1",
  toggleRow:
    "flex items-center justify-between gap-6 rounded-lg border border-border p-4",
  summary:
    "grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 rounded-lg border border-border p-4 text-sm",
  summaryTerm: "text-muted-foreground",
  summaryValue: "truncate",
  footer: "flex items-center justify-between",
  error: "text-sm text-destructive",
} as const;
