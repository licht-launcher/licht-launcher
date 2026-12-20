import type { InstallOptions } from "@installer/api/commands";
import { chooseFolder } from "@installer/api/window";
import { installAction } from "@installer/features/setup/lib/install-action";
import type { InstallerState } from "@installer/lib/generated/InstallerState";
import { useMutation } from "@tanstack/react-query";
import { useId, useState } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { messageOf } from "@/lib/errors";

import { customizeViewStyles as styles } from "./customize-view.styles";

const STEPS = ["location", "shortcuts", "review"] as const;
type Step = (typeof STEPS)[number];

const TITLES: Record<Step, string> = {
  location: "Choose a folder",
  shortcuts: "Shortcuts",
  review: "Ready to install",
};

/** The step-by-step install: folder, shortcuts, then a summary. */
export function CustomizeView({
  state,
  initial,
  onCancel,
  onInstall,
}: {
  state: InstallerState;
  initial: InstallOptions;
  onCancel: () => void;
  onInstall: (options: InstallOptions) => void;
}) {
  const [index, setIndex] = useState(0);
  const [options, setOptions] = useState(initial);
  const step = STEPS[index] ?? "location";
  const last = index === STEPS.length - 1;
  const canContinue = step !== "location" || options.directory.trim() !== "";

  return (
    <section aria-label="Customize installation" className={styles.root}>
      <header className={styles.header}>
        <p className={styles.step}>
          Step {index + 1} of {STEPS.length}
        </p>
        <h1 className={styles.title}>{TITLES[step]}</h1>
      </header>
      <div className={styles.body}>
        {step === "location" ? (
          <LocationStep
            directory={options.directory}
            onChange={(directory) => setOptions({ ...options, directory })}
          />
        ) : step === "shortcuts" ? (
          <ShortcutsStep
            shortcuts={options.shortcuts}
            onChange={(shortcuts) => setOptions({ ...options, shortcuts })}
          />
        ) : (
          <ReviewStep state={state} options={options} />
        )}
      </div>
      <footer className={styles.footer}>
        <Button
          type="button"
          variant="ghost"
          onClick={() => (index === 0 ? onCancel() : setIndex(index - 1))}
        >
          {index === 0 ? "Cancel" : "Back"}
        </Button>
        <Button
          type="button"
          disabled={!canContinue}
          onClick={() =>
            last
              ? onInstall({ ...options, directory: options.directory.trim() })
              : setIndex(index + 1)
          }
        >
          {last ? installAction(state) : "Next"}
        </Button>
      </footer>
    </section>
  );
}

function LocationStep({
  directory,
  onChange,
}: {
  directory: string;
  onChange: (directory: string) => void;
}) {
  const inputId = useId();
  const browse = useMutation({
    mutationFn: () => chooseFolder(directory),
    onSuccess: (folder) => {
      if (folder !== null) onChange(folder);
    },
  });
  return (
    <>
      <label htmlFor={inputId} className={styles.label}>
        Install folder
      </label>
      <div className={styles.folderRow}>
        <Input
          id={inputId}
          className={styles.folderInput}
          value={directory}
          onChange={(event) => onChange(event.target.value)}
        />
        <Button
          type="button"
          variant="outline"
          disabled={browse.isPending}
          onClick={() => browse.mutate()}
        >
          Browse…
        </Button>
      </div>
      <p className={styles.description}>
        Your instances and settings are kept apart from this folder, so they
        stay when Licht Launcher is updated or moved.
      </p>
      {browse.isError ? (
        <p role="alert" className={styles.error}>
          Could not open the folder picker: {messageOf(browse.error)}
        </p>
      ) : null}
    </>
  );
}

function ShortcutsStep({
  shortcuts,
  onChange,
}: {
  shortcuts: boolean;
  onChange: (shortcuts: boolean) => void;
}) {
  const labelId = useId();
  return (
    <div className={styles.toggleRow}>
      <div>
        <p id={labelId} className={styles.label}>
          Create shortcuts
        </p>
        <p className={styles.description}>
          Adds Licht Launcher to the Start menu and the desktop.
        </p>
      </div>
      <Switch
        aria-labelledby={labelId}
        checked={shortcuts}
        onCheckedChange={onChange}
      />
    </div>
  );
}

function ReviewStep({
  state,
  options,
}: {
  state: InstallerState;
  options: InstallOptions;
}) {
  return (
    <dl className={styles.summary}>
      <dt className={styles.summaryTerm}>Version</dt>
      <dd className={styles.summaryValue}>{state.version}</dd>
      <dt className={styles.summaryTerm}>Folder</dt>
      <dd className={styles.summaryValue} title={options.directory}>
        {options.directory.trim()}
      </dd>
      <dt className={styles.summaryTerm}>Shortcuts</dt>
      <dd className={styles.summaryValue}>
        {options.shortcuts ? "Start menu and desktop" : "None"}
      </dd>
    </dl>
  );
}
