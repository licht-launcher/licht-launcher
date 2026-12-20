export const welcomeViewStyles = {
  root: "relative flex h-full flex-col items-center justify-center gap-6 px-10 pb-6",
  customize: "absolute top-0 right-4",
  hero: "flex flex-col items-center gap-3 text-center",
  logo: "size-24 select-none",
  title: "font-brand text-3xl font-medium tracking-tight",
  detail: "text-sm text-muted-foreground",
  install: "h-11 w-56 text-base",
  legal: "absolute bottom-4 text-xs text-muted-foreground",
  legalLink: "h-auto p-0 text-xs",
  error: "text-xs text-destructive",
} as const;
