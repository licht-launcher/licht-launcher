export const setupScreenStyles = {
  root: "flex h-screen flex-col justify-center gap-6 p-10 text-foreground",
  header: "flex flex-col gap-1",
  title: "font-brand text-2xl font-medium",
  detail: "text-sm text-muted-foreground",
  field: "flex flex-col gap-2",
  label: "text-sm font-medium",
  actions: "flex items-center gap-3",
  status: "flex items-center gap-2 text-sm text-muted-foreground",
  error: "text-sm text-destructive",
} as const;
