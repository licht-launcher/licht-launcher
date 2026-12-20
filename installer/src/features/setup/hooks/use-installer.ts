import {
  getInstallerState,
  installLauncher,
  launchLauncher,
} from "@installer/api/commands";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

const STATE_KEY = ["installer-state"] as const;

/** The installer's state and the two things it does: install, then open. */
export function useInstaller() {
  const queryClient = useQueryClient();
  const state = useQuery({ queryKey: STATE_KEY, queryFn: getInstallerState });
  const install = useMutation({
    mutationFn: (directory: string) => installLauncher(directory),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: STATE_KEY }),
  });
  const launch = useMutation({ mutationFn: () => launchLauncher() });
  return { state, install, launch };
}
