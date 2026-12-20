import { useQuery } from "@tanstack/react-query";
import { BoxesIcon, DownloadIcon, TriangleAlertIcon } from "lucide-react";

import { listContentTargets } from "@/api/commands";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { EmptyState } from "@/components/ui/empty-state";
import { Spinner } from "@/components/ui/spinner";
import { useInstallContent } from "@/features/discover/hooks/use-install-content";
import { InstanceIcon } from "@/features/instances/components/instance-icon";
import { friendlyError, messageOf } from "@/lib/errors";
import type { ContentTarget } from "@/lib/generated/ContentTarget";
import type { ContentTargetStatus } from "@/lib/generated/ContentTargetStatus";
import type { ProjectDetails } from "@/lib/generated/ProjectDetails";
import type { ProjectKind } from "@/lib/generated/ProjectKind";
import type { ProjectVersionItem } from "@/lib/generated/ProjectVersionItem";
import { cn } from "@/lib/utils";

import { contentInstallDialogStyles } from "./content-install-dialog.styles";

/** The line under an instance's name. */
function detail(status: ContentTargetStatus): string {
  switch (status.type) {
    case "compatible":
      return status.replaces
        ? `${status.versionName} · replaces the installed version`
        : status.versionName;
    case "installed":
      return `${status.versionName} · already installed`;
    case "preparing":
      return "Still installing";
    case "platformUnknown":
      return "Minecraft version unknown";
    case "unreadable":
      return "Could not read this instance";
    case "incompatible":
      return "No compatible version";
  }
}

/** Instances that can take a version come first; the core keeps them in name order. */
function compatibleFirst(targets: readonly ContentTarget[]): ContentTarget[] {
  return [...targets].sort(
    (left, right) =>
      Number(right.status.type === "compatible") -
      Number(left.status.type === "compatible"),
  );
}

/**
 * Picks the instance to install a mod, resource pack or shader into. Each instance
 * gets the newest of `versions` that runs on it.
 */
export function ContentInstallDialog({
  open,
  onOpenChange,
  project,
  kind,
  versions,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  project: ProjectDetails;
  kind: ProjectKind;
  /** Candidate versions, newest first: all of them, or the one the user picked. */
  versions: readonly ProjectVersionItem[];
}) {
  const targets = useQuery({
    queryKey: [
      "content-targets",
      project.source,
      kind,
      project.id,
      versions.map((version) => version.id),
    ],
    queryFn: () =>
      listContentTargets({
        source: project.source,
        kind,
        projectId: project.id,
        versions,
      }),
    enabled: open,
    staleTime: 0,
    retry: false,
  });
  const install = useInstallContent(project, kind, () => onOpenChange(false));
  const installingFolder = install.isPending ? install.variables.folder : null;

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!install.isPending) onOpenChange(next);
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Install {project.name}</DialogTitle>
          <DialogDescription>
            {versions.length === 1
              ? `Pick an instance for ${versions[0]?.name}.`
              : "Pick an instance. It gets the newest version that runs on it."}
          </DialogDescription>
        </DialogHeader>
        {targets.isPending ? (
          <div className={contentInstallDialogStyles.state}>
            <Spinner />
          </div>
        ) : targets.isError ? (
          <EmptyState
            icon={<TriangleAlertIcon />}
            title="Could not load your instances"
            description={friendlyError(messageOf(targets.error))}
          />
        ) : targets.data.length === 0 ? (
          <EmptyState
            icon={<BoxesIcon />}
            title="No instances yet"
            description="Create an instance first, then install this here."
          />
        ) : (
          <ul
            aria-label="Instances"
            className={contentInstallDialogStyles.list}
          >
            {compatibleFirst(targets.data).map((target) => {
              const { status } = target;
              const compatible = status.type === "compatible";
              return (
                <li
                  key={target.folder}
                  className={cn(
                    contentInstallDialogStyles.row,
                    !compatible && contentInstallDialogStyles.disabledRow,
                  )}
                >
                  <InstanceIcon iconPath={target.iconPath} />
                  <div className={contentInstallDialogStyles.text}>
                    <span className={contentInstallDialogStyles.name}>
                      {target.name}
                    </span>
                    <span className={contentInstallDialogStyles.detail}>
                      {detail(status)}
                    </span>
                  </div>
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    aria-label={`Install in ${target.name}`}
                    disabled={!compatible || install.isPending}
                    onClick={() => {
                      if (status.type !== "compatible") return;
                      install.mutate({
                        folder: target.folder,
                        instanceName: target.name,
                        versionId: status.versionId,
                      });
                    }}
                  >
                    {installingFolder === target.folder ? (
                      <Spinner />
                    ) : (
                      <DownloadIcon aria-hidden />
                    )}
                    Install
                  </Button>
                </li>
              );
            })}
          </ul>
        )}
      </DialogContent>
    </Dialog>
  );
}
