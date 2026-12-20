import {
  FileTextIcon,
  ImagesIcon,
  LayersIcon,
  TriangleAlertIcon,
} from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";

import { EmptyState } from "@/components/ui/empty-state";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Spinner } from "@/components/ui/spinner";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { ContentInstallDialog } from "@/features/discover/components/content-install-dialog";
import { ModpackDescription } from "@/features/discover/components/modpack-description";
import { ModpackGallery } from "@/features/discover/components/modpack-gallery";
import { ModpackHeader } from "@/features/discover/components/modpack-header";
import { ModpackReinstallDialog } from "@/features/discover/components/modpack-reinstall-dialog";
import { ModpackSidebar } from "@/features/discover/components/modpack-sidebar";
import { ModpackVersions } from "@/features/discover/components/modpack-versions";
import { useInstallModpack } from "@/features/discover/hooks/use-install-modpack";
import {
  useModpackVersions,
  useProject,
} from "@/features/discover/hooks/use-modpacks";
import { defaultVersionId } from "@/features/discover/lib/default-version";
import { KIND_BY_VALUE } from "@/features/discover/lib/filter-options";
import { hasInstalledModpack } from "@/features/discover/lib/installed-modpack";
import { useInstanceList } from "@/features/new-instance/hooks/use-instance-names";
import { uniqueName } from "@/features/new-instance/model/create-state";
import { friendlyError, messageOf } from "@/lib/errors";
import type { ModpackSource } from "@/lib/generated/ModpackSource";
import type { ProjectDetails } from "@/lib/generated/ProjectDetails";
import type { ProjectKind } from "@/lib/generated/ProjectKind";
import type { ProjectVersionItem } from "@/lib/generated/ProjectVersionItem";

import { modpackPageStyles } from "./modpack-page.styles";

/** Kinds installed into an existing instance rather than as a new one. */
const CONTENT_KINDS: ReadonlySet<ProjectKind> = new Set([
  "mod",
  "resourcePack",
  "shader",
]);

/**
 * Store page for one project: header, tabs on the left, sidebar on the right.
 * A modpack installs as a new instance; a mod, resource pack or shader installs
 * into an instance picked in a dialog. Data packs cannot be installed here.
 */
export function ModpackPage({
  kind,
  source,
  projectId,
}: {
  kind: ProjectKind;
  source: ModpackSource;
  projectId: string;
}) {
  const modpack = useProject(source, kind, projectId);
  const singular = KIND_BY_VALUE.get(kind)?.singular ?? "project";

  return (
    <div className={modpackPageStyles.root}>
      {modpack.isPending ? (
        <div className={modpackPageStyles.state}>
          <Spinner />
        </div>
      ) : modpack.isError ? (
        <EmptyState
          icon={<TriangleAlertIcon />}
          title={`Could not load this ${singular}`}
          description={friendlyError(messageOf(modpack.error))}
        />
      ) : (
        <ModpackContent
          modpack={modpack.data}
          kind={kind}
          singular={singular}
        />
      )}
    </div>
  );
}

function ModpackContent({
  modpack,
  kind,
  singular,
}: {
  modpack: ProjectDetails;
  kind: ProjectKind;
  singular: string;
}) {
  const installable = kind === "modpack";
  const contentInstallable = CONTENT_KINDS.has(kind);
  const versions = useModpackVersions(modpack.source, kind, modpack.id);
  const instanceList = useInstanceList();
  const instances = instanceList.data ?? [];
  const install = useInstallModpack(modpack);
  const hasGallery = modpack.gallery.length > 0;
  const latestVersionId = defaultVersionId(versions.data ?? []);
  const [confirmVersionId, setConfirmVersionId] = useState<string | null>(null);
  // The versions the instance picker offers; `null` while it is closed.
  const [contentVersions, setContentVersions] = useState<
    readonly ProjectVersionItem[] | null
  >(null);
  const takenNames = instances.map((instance) => instance.name);
  const alreadyInstalled = hasInstalledModpack(
    instances,
    modpack.source,
    modpack.id,
  );

  function installVersion(versionId: string) {
    if (install.isPending) {
      return;
    }
    install.mutate({
      name: uniqueName(modpack.name, takenNames),
      versionId,
    });
  }

  function requestInstall(versionId: string) {
    if (install.isPending || instanceList.isPending) {
      return;
    }
    if (alreadyInstalled) {
      setConfirmVersionId(versionId);
      return;
    }
    installVersion(versionId);
  }

  function confirmInstall() {
    if (confirmVersionId === null) {
      return;
    }
    const versionId = confirmVersionId;
    setConfirmVersionId(null);
    installVersion(versionId);
  }

  function installLatest() {
    if (versions.isError) {
      toast.error(friendlyError(messageOf(versions.error)));
      return;
    }
    if (latestVersionId === null) {
      toast.error("This pack has no versions to install.");
      return;
    }
    requestInstall(latestVersionId);
  }

  function pickInstance() {
    if (versions.isError) {
      toast.error(friendlyError(messageOf(versions.error)));
      return;
    }
    if (!versions.data || versions.data.length === 0) {
      toast.error(`This ${singular} has no versions to install.`);
      return;
    }
    setContentVersions(versions.data);
  }

  function pickInstanceFor(versionId: string) {
    const version = versions.data?.find((item) => item.id === versionId);
    if (version) {
      setContentVersions([version]);
    }
  }

  return (
    <>
      <ModpackHeader
        modpack={modpack}
        disabled={
          versions.isPending || instanceList.isPending || install.isPending
        }
        pending={install.isPending}
        onInstall={
          installable
            ? installLatest
            : contentInstallable
              ? pickInstance
              : undefined
        }
      />
      <div className={modpackPageStyles.layout}>
        <Tabs defaultValue="description" className={modpackPageStyles.tabs}>
          <TabsList variant="sliding" className={modpackPageStyles.tabsList}>
            <TabsTrigger
              value="description"
              className={modpackPageStyles.tabsTrigger}
            >
              <FileTextIcon aria-hidden />
              Description
            </TabsTrigger>
            {hasGallery && (
              <TabsTrigger
                value="gallery"
                className={modpackPageStyles.tabsTrigger}
              >
                <ImagesIcon aria-hidden />
                Gallery
              </TabsTrigger>
            )}
            <TabsTrigger
              value="versions"
              className={modpackPageStyles.tabsTrigger}
            >
              <LayersIcon aria-hidden />
              Versions
              {/* Keeps the count a separate word in the tab's name. */}
              {versions.data && " "}
              {versions.data && (
                <span className={modpackPageStyles.tabCount}>
                  {versions.data.length}
                </span>
              )}
            </TabsTrigger>
          </TabsList>
          <TabsContent
            value="description"
            className={modpackPageStyles.tabContent}
          >
            <ScrollArea className={modpackPageStyles.tabScroll}>
              <div className={modpackPageStyles.tabBody}>
                <ModpackDescription html={modpack.descriptionHtml} />
              </div>
            </ScrollArea>
          </TabsContent>
          {hasGallery && (
            <TabsContent
              value="gallery"
              className={modpackPageStyles.tabContent}
            >
              <ScrollArea className={modpackPageStyles.tabScroll}>
                <div className={modpackPageStyles.tabBody}>
                  <ModpackGallery images={modpack.gallery} />
                </div>
              </ScrollArea>
            </TabsContent>
          )}
          <TabsContent
            value="versions"
            className={modpackPageStyles.tabContent}
          >
            <ModpackVersions
              source={modpack.source}
              kind={kind}
              projectId={modpack.id}
              installing={
                installable && (instanceList.isPending || install.isPending)
              }
              onInstall={
                installable
                  ? requestInstall
                  : contentInstallable
                    ? pickInstanceFor
                    : undefined
              }
            />
          </TabsContent>
        </Tabs>
        <aside
          aria-label={`About this ${singular}`}
          className={modpackPageStyles.aside}
        >
          <ScrollArea className={modpackPageStyles.asideScroll}>
            <ModpackSidebar modpack={modpack} />
          </ScrollArea>
        </aside>
      </div>
      <ModpackReinstallDialog
        open={confirmVersionId !== null}
        pending={install.isPending}
        onOpenChange={(open) => {
          if (!open) {
            setConfirmVersionId(null);
          }
        }}
        onConfirm={confirmInstall}
      />
      {contentVersions && (
        <ContentInstallDialog
          open
          onOpenChange={(open) => {
            if (!open) {
              setContentVersions(null);
            }
          }}
          project={modpack}
          kind={kind}
          versions={contentVersions}
        />
      )}
    </>
  );
}
