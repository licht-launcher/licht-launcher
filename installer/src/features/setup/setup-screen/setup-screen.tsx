import { useInstaller } from "@installer/features/setup/hooks/use-installer";
import { installAction } from "@installer/features/setup/lib/install-action";
import type { InstallerState } from "@installer/lib/generated/InstallerState";
import { PackageXIcon } from "lucide-react";
import { useId, useState } from "react";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { messageOf } from "@/lib/errors";

import { setupScreenStyles as styles } from "./setup-screen.styles";

export function SetupScreen() {
  const { state } = useInstaller();

  if (state.isPending) {
    return (
      <main className={styles.root}>
        <Spinner />
      </main>
    );
  }
  if (state.isError) {
    return (
      <main className={styles.root}>
        <p role="alert" className={styles.error}>
          Could not read this computer's installation: {messageOf(state.error)}
        </p>
      </main>
    );
  }
  if (!state.data.bundled) {
    return (
      <main className={styles.root}>
        <EmptyState
          icon={<PackageXIcon />}
          title="Nothing to install"
          description="This build of the installer does not contain Licht Launcher."
        />
      </main>
    );
  }
  return <SetupForm state={state.data} />;
}

function SetupForm({ state }: { state: InstallerState }) {
  const { install, launch } = useInstaller();
  const folderId = useId();
  const [directory, setDirectory] = useState(
    state.installed?.directory ?? state.defaultDirectory,
  );
  const action = installAction(state);

  return (
    <main className={styles.root}>
      <header className={styles.header}>
        <h1 className={styles.title}>Licht Launcher {state.version}</h1>
        <p className={styles.detail}>
          {state.installed
            ? `Version ${state.installed.version} is installed in ${state.installed.directory}.`
            : "Licht Launcher is not installed for this user yet."}
        </p>
      </header>
      {install.isSuccess ? (
        <>
          <p role="status" className={styles.detail}>
            Licht Launcher is installed.
          </p>
          <div className={styles.actions}>
            <Button
              type="button"
              disabled={launch.isPending}
              onClick={() => launch.mutate()}
            >
              Open Licht Launcher
            </Button>
          </div>
          {launch.isError ? (
            <p role="alert" className={styles.error}>
              {messageOf(launch.error)}
            </p>
          ) : null}
        </>
      ) : (
        <form
          className={styles.field}
          onSubmit={(event) => {
            event.preventDefault();
            install.mutate(directory);
          }}
        >
          <label htmlFor={folderId} className={styles.label}>
            Install folder
          </label>
          <Input
            id={folderId}
            value={directory}
            disabled={install.isPending}
            onChange={(event) => setDirectory(event.target.value)}
          />
          <div className={styles.actions}>
            <Button
              type="submit"
              disabled={install.isPending || directory.trim() === ""}
            >
              {action}
            </Button>
            {install.isPending ? (
              <span className={styles.status}>
                <Spinner aria-hidden />
                Installing…
              </span>
            ) : null}
          </div>
          {install.isError ? (
            <p role="alert" className={styles.error}>
              {messageOf(install.error)}
            </p>
          ) : null}
        </form>
      )}
    </main>
  );
}
