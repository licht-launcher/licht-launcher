import {
  getInstallerState,
  type InstallOptions,
  installLauncher,
  launchLauncher,
} from "@installer/api/commands";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

const STATE_KEY = ["installer-state"] as const;

/** The installer's state, read once. */
export function useInstallerState() {
  return useQuery({ queryKey: STATE_KEY, queryFn: getInstallerState });
}

/** Installs, then opens the launcher. */
export function useInstallActions() {
  const queryClient = useQueryClient();
  const install = useMutation({
    mutationFn: (options: InstallOptions) => installLauncher(options),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: STATE_KEY }),
  });
  const launch = useMutation({ mutationFn: () => launchLauncher() });
  return { install, launch };
}
