import { createFileRoute } from "@tanstack/react-router";
import { SearchXIcon } from "lucide-react";

import { EmptyState } from "@/components/ui/empty-state";
import { PageTransition } from "@/components/ui/page-transition";
import {
  parseKindSlug,
  parseModpackSource,
} from "@/features/discover/lib/discover-search";
import { ModpackPage } from "@/features/discover/modpack-page";

export const Route = createFileRoute("/_app/discover/$kind/$source/$projectId")(
  {
    component: ProjectRoute,
  },
);

function ProjectRoute() {
  const params = Route.useParams();
  const kind = parseKindSlug(params.kind);
  const source = parseModpackSource(params.source);
  return (
    <PageTransition
      animationKey={`${params.kind}/${params.source}/${params.projectId}`}
    >
      {kind === null || source === null ? (
        <EmptyState
          icon={<SearchXIcon />}
          title="Project not found"
          description="This link points to an unknown kind of project or source."
        />
      ) : (
        <ModpackPage
          // Another project starts with a fresh install form, not this one's picks.
          key={`${kind}/${source}/${params.projectId}`}
          kind={kind}
          source={source}
          projectId={params.projectId}
        />
      )}
    </PageTransition>
  );
}
