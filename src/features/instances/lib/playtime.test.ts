import { describe, expect, it } from "vitest";

import { formatPlaytime } from "@/features/instances/lib/playtime";

describe("formatPlaytime", () => {
  it("returns null when nothing has been played", () => {
    expect(formatPlaytime(0)).toBeNull();
    expect(formatPlaytime(-5)).toBeNull();
    expect(formatPlaytime(Number.NaN)).toBeNull();
  });

  it("shows less than a minute for short sessions", () => {
    expect(formatPlaytime(1)).toBe("< 1m");
    expect(formatPlaytime(59)).toBe("< 1m");
  });

  it("shows whole minutes below an hour", () => {
    expect(formatPlaytime(60)).toBe("1m");
    expect(formatPlaytime(45 * 60 + 59)).toBe("45m");
  });

  it("shows hours and minutes, dropping zero minutes", () => {
    expect(formatPlaytime(3 * 3600 + 12 * 60)).toBe("3h 12m");
    expect(formatPlaytime(2 * 3600)).toBe("2h");
    expect(formatPlaytime(250 * 3600 + 30)).toBe("250h");
  });
});
