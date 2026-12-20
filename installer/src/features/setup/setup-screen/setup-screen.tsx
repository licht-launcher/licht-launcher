import type { InstallOptions } from "@installer/api/commands";
import { closeWindow } from "@installer/api/window";
import { CustomizeView } from "@installer/features/setup/components/customize-view";
import { InstallStatus } from "@installer/features/setup/components/install-status";
import { WelcomeView } from "@installer/features/setup/components/welcome-view";
import { WindowBar } from "@installer/features/setup/components/window-bar";
import {
  useInstallActions,
  useInstallerState,
} from "@installer/features/setup/hooks/use-installer";
import type { InstallerState } from "@installer/lib/generated/InstallerState";
import { useMutation } from "@tanstack/react-query";
import { PackageXIcon } from "lucide-react";
import { type ReactNode, useState } from "react";
import { EmptyState } from "@/components/ui/empty-state";
import { PageTransition } from "@/components/ui/page-transition";
import { Spinner } from "@/components/ui/spinner";
import { messageOf } from "@/lib/errors";

import { setupScreenStyles as styles } from "./setup-screen.styles";

export function SetupScreen() {
  const state = useInstallerState();
  return (
    <div className={styles.root}>
      <WindowBar />
      <main className={styles.content}>
        {state.isPending ? (
          <Centered>
            <Spinner />
          </Centered>
        ) : state.isError ? (
          <Centered>
            <p role="alert" className={styles.error}>
              Could not read this computer's installation:{" "}
              {messageOf(state.error)}
            </p>
          </Centered>
        ) : state.data.bundled ? (
          <SetupFlow state={state.data} />
        ) : (
          <Centered>
            <EmptyState
              icon={<PackageXIcon />}
              title="Nothing to install"
              description="This build of the installer does not contain Licht Launcher."
            />
          </Centered>
        )}
      </main>
    </div>
  );
}

function Centered({ children }: { children: ReactNode }) {
  return <div className={styles.centered}>{children}</div>;
}

/** Welcome or the customized steps, then the same install, done and failed screens. */
function SetupFlow({ state }: { state: InstallerState }) {
  const defaults: InstallOptions = {
    directory: state.installed?.directory ?? state.defaultDirectory,
    shortcuts: true,
  };
  const [customizing, setCustomizing] = useState(false);
  const [chosen, setChosen] = useState(defaults);
  const { install, launch } = useInstallActions();
  const close = useMutation({ mutationFn: () => closeWindow() });
  const start = (options: InstallOptions) => {
    setChosen(options);
    install.mutate(options);
  };
  const closeError = close.isError ? messageOf(close.error) : null;

  let view: ReactNode;
  let key: string;
  if (install.isPending) {
    key = "installing";
    view = <InstallStatus phase="installing" />;
  } else if (install.isSuccess) {
    key = "done";
    view = (
      <InstallStatus
        phase="done"
        launching={launch.isPending}
        launchError={launch.isError ? messageOf(launch.error) : closeError}
        onLaunch={() => launch.mutate()}
        onClose={() => close.mutate()}
      />
    );
  } else if (install.isError) {
    key = "failed";
    view = (
      <InstallStatus
        phase="failed"
        error={[messageOf(install.error), closeError].filter(Boolean).join(" ")}
        onRetry={() => start(chosen)}
        onChangeOptions={() => {
          install.reset();
          setCustomizing(true);
        }}
        onClose={() => close.mutate()}
      />
    );
  } else if (customizing) {
    key = "customize";
    view = (
      <CustomizeView
        state={state}
        initial={chosen}
        onCancel={() => setCustomizing(false)}
        onInstall={start}
      />
    );
  } else {
    key = "welcome";
    view = (
      <WelcomeView
        state={state}
        onInstall={() => start(defaults)}
        onCustomize={() => setCustomizing(true)}
      />
    );
  }
  return <PageTransition animationKey={key}>{view}</PageTransition>;
}
