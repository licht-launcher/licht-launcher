import { useQuery } from "@tanstack/react-query";
import { convertFileSrc } from "@tauri-apps/api/core";
import { ImageIcon, ImageOffIcon } from "lucide-react";
import { Fragment, useState } from "react";
import { listInstanceScreenshots } from "@/api/commands";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { EmptyState } from "@/components/ui/empty-state";
import { Progress } from "@/components/ui/progress";
import { ScrollArea } from "@/components/ui/scroll-area";
import { useScreenshotGrid } from "@/features/instances/hooks/use-screenshot-grid";
import { formatFileCreated } from "@/features/instances/lib/files-table";
import type { InstanceScreenshot } from "@/lib/generated/InstanceScreenshot";
import { cn } from "@/lib/utils";

import { screenshotsSectionStyles as styles } from "./screenshots-section.styles";

function columnClass(columns: number): string {
  return styles.columns[columns - 1] ?? styles.columns[0];
}

/** Asset URL for a screenshot, or `null` outside the Tauri webview. */
function screenshotSrc(path: string): string | null {
  try {
    return convertFileSrc(path);
  } catch {
    return null;
  }
}

export function ScreenshotsSection({ folder }: { folder: string | null }) {
  const [selected, setSelected] = useState<InstanceScreenshot | null>(null);
  const listing = useQuery({
    queryKey: ["instance-screenshots", folder],
    queryFn: () => listInstanceScreenshots(folder ?? ""),
    enabled: folder !== null,
  });

  return (
    <section aria-label="Instance screenshots" className={styles.root}>
      {folder === null ? (
        <p className={styles.message}>
          Select an instance to see its screenshots.
        </p>
      ) : listing.isPending ? (
        <Progress
          aria-label="Loading screenshots"
          className={styles.progress}
        />
      ) : listing.isError ? (
        <p className={styles.errorText}>Could not list the screenshots.</p>
      ) : listing.data.length === 0 ? (
        <EmptyState
          icon={<ImageIcon />}
          title="No screenshots yet"
          description="Press F2 in game to take one. It will show up here."
        />
      ) : (
        <ScreenshotGrid screenshots={listing.data} onOpen={setSelected} />
      )}
      <ScreenshotViewer
        screenshot={selected}
        onClose={() => {
          setSelected(null);
        }}
      />
    </section>
  );
}

function ScreenshotGrid({
  screenshots,
  onOpen,
}: {
  screenshots: InstanceScreenshot[];
  onOpen: (screenshot: InstanceScreenshot) => void;
}) {
  const { viewportRef, columns, rows, virtualizer, virtualRows } =
    useScreenshotGrid(screenshots);
  const lastEnd = virtualRows[virtualRows.length - 1]?.end ?? 0;
  const trailing = virtualizer.getTotalSize() - lastEnd;

  return (
    <ScrollArea className={styles.scrollArea} viewportRef={viewportRef}>
      <ul aria-label="Screenshots" className={styles.list}>
        {virtualRows.map((virtualRow, position) => {
          const gap = virtualRow.start - (virtualRows[position - 1]?.end ?? 0);
          return (
            <Fragment key={virtualRow.key}>
              {gap > 0 ? (
                <li aria-hidden="true" style={{ height: gap }} />
              ) : null}
              <li
                data-index={virtualRow.index}
                ref={virtualizer.measureElement}
                className={cn(styles.row, columnClass(columns))}
              >
                {rows[virtualRow.index]?.map((screenshot) => (
                  <ScreenshotTile
                    key={screenshot.path}
                    screenshot={screenshot}
                    onOpen={onOpen}
                  />
                ))}
              </li>
            </Fragment>
          );
        })}
        {virtualRows.length > 0 && trailing > 0 ? (
          <li aria-hidden="true" style={{ height: trailing }} />
        ) : null}
      </ul>
    </ScrollArea>
  );
}

function ScreenshotTile({
  screenshot,
  onOpen,
}: {
  screenshot: InstanceScreenshot;
  onOpen: (screenshot: InstanceScreenshot) => void;
}) {
  return (
    <button
      type="button"
      className={styles.tile}
      aria-label={`Open ${screenshot.name}`}
      onClick={() => {
        onOpen(screenshot);
      }}
    >
      <span className={styles.thumbnailFrame}>
        <ScreenshotImage
          screenshot={screenshot}
          className={styles.thumbnail}
          lazy
        />
      </span>
      <span className={styles.tileName}>{screenshot.name}</span>
    </button>
  );
}

function ScreenshotImage({
  screenshot,
  className,
  lazy = false,
}: {
  screenshot: InstanceScreenshot;
  className: string;
  lazy?: boolean;
}) {
  const src = screenshotSrc(screenshot.path);
  if (src === null) {
    return (
      <span className={styles.thumbnailFallback}>
        <ImageOffIcon aria-hidden className={styles.thumbnailFallbackIcon} />
      </span>
    );
  }
  return (
    <img
      src={src}
      alt={screenshot.name}
      loading={lazy ? "lazy" : undefined}
      decoding="async"
      draggable={false}
      className={className}
    />
  );
}

function ScreenshotViewer({
  screenshot,
  onClose,
}: {
  screenshot: InstanceScreenshot | null;
  onClose: () => void;
}) {
  return (
    <Dialog
      open={screenshot !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      {screenshot !== null ? (
        <DialogContent className={styles.viewer}>
          <DialogHeader className={styles.viewerHeader}>
            <DialogTitle className={styles.viewerTitle}>
              {screenshot.name}
            </DialogTitle>
            <DialogDescription>
              {formatFileCreated(screenshot.modified)}
            </DialogDescription>
          </DialogHeader>
          <div className={styles.viewerImageFrame}>
            <ScreenshotImage
              screenshot={screenshot}
              className={styles.viewerImage}
            />
          </div>
        </DialogContent>
      ) : null}
    </Dialog>
  );
}
