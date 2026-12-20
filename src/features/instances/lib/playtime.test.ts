import { describe, expect, it } from "vitest";

import { formatPlaytime } from "@/features/instances/lib/playtime";

describe("formatPlaytime", () => {
  it("returns null when nothing has been played", () => {
    expect(formatPlaytime(0)).toBeNull();
    expect(formatPlaytime(-5)).toBeNull();
    expect(formatPlaytime(Number.NaN)).toBeNull();
  });

  it("says less than a minute for short sessions", () => {
    expect(formatPlaytime(1)).toBe("Less than a minute");
    expect(formatPlaytime(59)).toBe("Less than a minute");
  });

  it("spells out whole minutes below an hour", () => {
    expect(formatPlaytime(60)).toBe("1 minute");
    expect(formatPlaytime(45 * 60 + 59)).toBe("45 minutes");
  });

  it("spells out hours and minutes, dropping zero minutes", () => {
    expect(formatPlaytime(3 * 3600 + 12 * 60)).toBe("3 hours 12 minutes");
    expect(formatPlaytime(3600 + 60)).toBe("1 hour 1 minute");
    expect(formatPlaytime(2 * 3600)).toBe("2 hours");
    expect(formatPlaytime(250 * 3600 + 30)).toBe("250 hours");
  });
});
