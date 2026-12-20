import { CircleAlertIcon, CircleCheckIcon } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";

import { installStatusStyles as styles } from "./install-status.styles";

type Status =
  | { phase: "installing" }
  | {
      phase: "done";
      launching: boolean;
      launchError: string | null;
      onLaunch: () => void;
      onClose: () => void;
    }
  | {
      phase: "failed";
      error: string;
      onRetry: () => void;
      onChangeOptions: () => void;
      onClose: () => void;
    };

/** What the installer shows once installing started, whichever path led here. */
export function InstallStatus(status: Status) {
  if (status.phase === "installing") {
    return (
      <section aria-label="Installing" aria-busy className={styles.root}>
        <h1 className={styles.title}>Installing Licht Launcher…</h1>
        <Progress
          aria-label="Installation progress"
          className={styles.progress}
        />
        <p className={styles.detail}>This takes a few seconds.</p>
      </section>
    );
  }
  if (status.phase === "done") {
    return (
      <section aria-label="Installed" className={styles.root}>
        <CircleCheckIcon aria-hidden className={styles.iconSuccess} />
        <h1 className={styles.title}>Licht Launcher is ready</h1>
        <div className={styles.actions}>
          <Button
            type="button"
            size="lg"
            disabled={status.launching}
            onClick={status.onLaunch}
          >
            Open Licht Launcher
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="lg"
            onClick={status.onClose}
          >
            Finish
          </Button>
        </div>
        {status.launchError ? (
          <p role="alert" className={styles.error}>
            {status.launchError}
          </p>
        ) : null}
      </section>
    );
  }
  return (
    <section aria-label="Installation failed" className={styles.root}>
      <CircleAlertIcon aria-hidden className={styles.iconError} />
      <h1 className={styles.title}>The installation did not finish</h1>
      <p role="alert" className={styles.error}>
        {status.error}
      </p>
      <div className={styles.actions}>
        <Button type="button" size="lg" onClick={status.onRetry}>
          Try again
        </Button>
        <Button
          type="button"
          variant="outline"
          size="lg"
          onClick={status.onChangeOptions}
        >
          Change options
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="lg"
          onClick={status.onClose}
        >
          Close
        </Button>
      </div>
    </section>
  );
}
