import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { installInstanceContent } from "@/api/commands";
import { instanceContentKey } from "@/features/instances/lib/content-query";
import { friendlyError, messageOf } from "@/lib/errors";
import type { ProjectDetails } from "@/lib/generated/ProjectDetails";
import type { ProjectKind } from "@/lib/generated/ProjectKind";

/**
 * Installs one version of a mod, resource pack or shader into an instance, then
 * reloads that instance's content list.
 */
export function useInstallContent(
  project: ProjectDetails,
  kind: ProjectKind,
  onInstalled: () => void,
) {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (input: {
      folder: string;
      instanceName: string;
      versionId: string;
    }) =>
      installInstanceContent({
        folder: input.folder,
        source: project.source,
        kind,
        projectId: project.id,
        versionId: input.versionId,
      }),
    onSuccess: (_, input) => {
      void queryClient.invalidateQueries({
        queryKey: instanceContentKey(input.folder),
      });
      toast.success(`Installed ${project.name} in ${input.instanceName}.`);
      onInstalled();
    },
    onError: (error: unknown) => {
      toast.error(friendlyError(messageOf(error)));
    },
  });
}
