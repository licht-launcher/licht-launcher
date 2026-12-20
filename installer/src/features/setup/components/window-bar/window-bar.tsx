import { closeWindow, minimizeWindow } from "@installer/api/window";
import { useMutation } from "@tanstack/react-query";
import { MinusIcon, XIcon } from "lucide-react";
import { Button } from "@/components/ui/button";

import { windowBarStyles as styles } from "./window-bar.styles";

/** The frameless window's title strip: drag to move, minimize and close. */
export function WindowBar() {
  const minimize = useMutation({ mutationFn: () => minimizeWindow() });
  const close = useMutation({ mutationFn: () => closeWindow() });
  const failed = minimize.isError || close.isError;
  return (
    <header className={styles.root}>
      <span data-tauri-drag-region className={styles.title}>
        Licht Launcher Setup
      </span>
      <div data-tauri-drag-region aria-hidden className={styles.drag} />
      {failed ? (
        <span role="alert" className={styles.error}>
          The window did not respond.
        </span>
      ) : null}
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        aria-label="Minimize"
        onClick={() => minimize.mutate()}
      >
        <MinusIcon aria-hidden />
      </Button>
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        aria-label="Close"
        onClick={() => close.mutate()}
      >
        <XIcon aria-hidden />
      </Button>
    </header>
  );
}
