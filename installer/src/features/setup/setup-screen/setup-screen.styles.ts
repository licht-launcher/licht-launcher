export const setupScreenStyles = {
  root: "flex h-screen flex-col overflow-hidden bg-sidebar text-sidebar-foreground select-none",
  content: "min-h-0 flex-1",
  centered: "flex h-full items-center justify-center px-10 pb-10",
  error: "text-sm text-destructive",
} as const;
