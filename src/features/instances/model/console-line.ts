import type { LogLevel } from "@/features/instances/lib/log-level";
import type { OutputStream } from "@/lib/generated/OutputStream";

export type ConsoleLine = {
  id: number;
  stream: OutputStream;
  line: string;
  /** Resolved at receipt so stack frames survive eviction of the header. */
  level?: LogLevel;
};
