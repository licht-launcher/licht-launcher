export const installStatusStyles = {
  root: "flex h-full flex-col items-center justify-center gap-5 px-10 pb-10 text-center",
  iconSuccess: "size-12 text-primary",
  iconError: "size-12 text-destructive",
  title: "font-brand text-2xl font-medium",
  detail: "max-w-md text-sm text-muted-foreground",
  progress: "w-72",
  actions: "flex items-center gap-3",
  error: "max-w-md text-sm text-destructive",
} as const;
