import { openDocument } from "@installer/api/commands";
import { installAction } from "@installer/features/setup/lib/install-action";
import type { InstallerState } from "@installer/lib/generated/InstallerState";
import type { LegalDocument } from "@installer/lib/generated/LegalDocument";
import { useMutation } from "@tanstack/react-query";
import { SlidersHorizontalIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import { messageOf } from "@/lib/errors";

import logo from "../../../../../../src-tauri/icons/128x128@2x.png";
import { welcomeViewStyles as styles } from "./welcome-view.styles";

/** The first screen: one button installs with the defaults. */
export function WelcomeView({
  state,
  onInstall,
  onCustomize,
}: {
  state: InstallerState;
  onInstall: () => void;
  onCustomize: () => void;
}) {
  const legal = useMutation({
    mutationFn: (name: LegalDocument) => openDocument(name),
  });
  return (
    <section aria-label="Install Licht Launcher" className={styles.root}>
      <Button
        type="button"
        variant="ghost"
        size="sm"
        className={styles.customize}
        onClick={onCustomize}
      >
        <SlidersHorizontalIcon aria-hidden />
        Customize installation
      </Button>
      <div className={styles.hero}>
        <img src={logo} alt="" className={styles.logo} />
        <h1 className={styles.title}>Licht Launcher</h1>
        <p className={styles.detail}>
          {state.installed
            ? `Version ${state.version} · version ${state.installed.version} is installed`
            : `Version ${state.version} · unofficial launcher for Minecraft: Java Edition`}
        </p>
      </div>
      <Button
        type="button"
        size="lg"
        className={styles.install}
        onClick={onInstall}
      >
        {installAction(state)}
      </Button>
      <p className={styles.legal}>
        By installing, you agree to the{" "}
        <Button
          type="button"
          variant="link"
          className={styles.legalLink}
          onClick={() => legal.mutate("terms")}
        >
          Terms of Use
        </Button>{" "}
        and the{" "}
        <Button
          type="button"
          variant="link"
          className={styles.legalLink}
          onClick={() => legal.mutate("privacy")}
        >
          Privacy Policy
        </Button>
        .
        {legal.isError ? (
          <span role="alert" className={styles.error}>
            {" "}
            Could not open it: {messageOf(legal.error)}
          </span>
        ) : null}
      </p>
    </section>
  );
}
